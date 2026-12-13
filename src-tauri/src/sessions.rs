use crate::config::agy_home;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const INITIAL_TAIL_BYTES: u64 = 6 * 1024 * 1024; // 6 MB per 03 §3.3
const MAX_STR_LEN: usize = 12_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRow {
    pub id: String,
    pub name: String,
    pub cwd: String,
    #[serde(rename = "createdAt")]
    pub created_at: u64,
    #[serde(rename = "updatedAt")]
    pub updated_at: u64,
    pub size: u64,
    pub live: bool,
    #[serde(rename = "livePids")]
    pub live_pids: Vec<u32>,
    pub running: bool,
    pub queued: usize,
    pub source: String,
    pub client: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub id: String,
    pub name: String,
    pub matches: Vec<SearchSnippet>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchSnippet {
    pub role: String,
    pub step: usize,
    pub snippet: String,
    pub created_at: String,
}

/// Brain directory for Antigravity CLI conversations (`~\.gemini\antigravity-cli\brain`,
/// overridable via `SH_TEST_BRAIN_DIR` for deterministic unit tests).
pub fn brain_dir() -> PathBuf {
    if let Ok(p) = std::env::var("SH_TEST_BRAIN_DIR") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    agy_home().join("antigravity-cli").join("brain")
}

pub fn transcript_path(session_id: &str) -> PathBuf {
    brain_dir()
        .join(session_id)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl")
}

pub fn transcript_mtime_ms(session_id: &str) -> Option<u64> {
    let meta = fs::metadata(transcript_path(session_id)).ok()?;
    let modified = meta.modified().ok()?;
    let dur = modified.duration_since(UNIX_EPOCH).ok()?;
    Some(dur.as_millis() as u64)
}

/// Extract the clean user text from `<USER_REQUEST>...</USER_REQUEST>` wrapper if present.
pub fn extract_user_request(raw: &str) -> String {
    if let Some(start) = raw.find("<USER_REQUEST>") {
        let after = &raw[start + "<USER_REQUEST>".len()..];
        if let Some(end) = after.find("</USER_REQUEST>") {
            return after[..end].trim().to_string();
        }
        return after.trim().to_string();
    }
    raw.trim().to_string()
}

fn trim_str(s: &str) -> String {
    if s.chars().count() <= MAX_STR_LEN {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(MAX_STR_LEN).collect();
        out.push_str(" …(cut)");
        out
    }
}

fn file_mtime_ms(p: &Path) -> u64 {
    fs::metadata(p)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn file_ctime_ms(p: &Path) -> u64 {
    fs::metadata(p)
        .ok()
        .and_then(|m| m.created().or_else(|_| m.modified()).ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Peek the first 256 KB of `transcript.jsonl` to find the first user prompt line for labeling (SES-10).
fn peek_first_label(transcript: &Path) -> Option<String> {
    let mut f = File::open(transcript).ok()?;
    let mut buf = vec![0u8; 256 * 1024];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    let text = String::from_utf8_lossy(&buf);
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            if v.get("type").and_then(|t| t.as_str()) == Some("USER_INPUT") {
                if let Some(content) = v.get("content").and_then(|c| c.as_str()) {
                    let clean = extract_user_request(content);
                    if let Some(first_line) = clean.lines().find(|l| !l.trim().is_empty()) {
                        let clipped: String = first_line.trim().chars().take(90).collect();
                        if !clipped.is_empty() {
                            return Some(clipped);
                        }
                    }
                }
            }
        }
    }
    None
}

fn compile_regexes(config: &Value, key: &str) -> Vec<Regex> {
    config
        .get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .filter_map(|pat| Regex::new(pat).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// List Antigravity sessions from `<agyHome>\antigravity-cli\brain` merged with runtime & global metadata.
pub fn list_sessions(
    config: &Value,
    global_meta: &Value,
    running_ids: &HashSet<String>,
    queued_counts: &std::collections::HashMap<String, usize>,
    limit: usize,
    pinned_ids: &HashSet<String>,
    query: Option<&str>,
) -> Value {
    let hide_names = compile_regexes(config, "sessionHideNames");
    let hide_cwds = compile_regexes(config, "sessionHideCwds");
    let q_lower = query.map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty());

    let dir = brain_dir();
    let mut rows: Vec<SessionRow> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let Some(id) = p.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
                continue;
            };
            let tr = p
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            if !tr.is_file() {
                continue;
            }

            let size = fs::metadata(&tr).map(|m| m.len()).unwrap_or(0);
            let updated_at = file_mtime_ms(&tr);
            let created_at = file_ctime_ms(&tr);
            let meta = global_meta.get(&id);
            let meta_name = meta
                .and_then(|m| m.get("name"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.to_string());
            let cwd = meta
                .and_then(|m| m.get("cwd"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let hosted = meta
                .and_then(|m| m.get("hosted"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let name = meta_name
                .or_else(|| peek_first_label(&tr))
                .or_else(|| {
                    Path::new(&cwd)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_string())
                })
                .unwrap_or_else(|| id.chars().take(12).collect());

            let is_pinned = pinned_ids.contains(&id);
            let is_running = running_ids.contains(&id);
            let q_cnt = queued_counts.get(&id).copied().unwrap_or(0);

            if !is_pinned && !is_running && !hosted {
                if hide_names.iter().any(|r| r.is_match(&name))
                    || (!cwd.is_empty() && hide_cwds.iter().any(|r| r.is_match(&cwd)))
                {
                    continue;
                }
            }

            if let Some(ref ql) = q_lower {
                let hay = format!("{} {} {}", id.to_lowercase(), name.to_lowercase(), cwd.to_lowercase());
                if !hay.contains(ql) {
                    continue;
                }
            }

            seen.insert(id.clone());
            rows.push(SessionRow {
                id,
                name,
                cwd,
                created_at,
                updated_at,
                size,
                live: is_running,
                live_pids: Vec::new(),
                running: is_running,
                queued: q_cnt,
                source: if hosted { "harness".into() } else { "cli".into() },
                client: if hosted { "omega".into() } else { "agy".into() },
            });
        }
    }

    // Also include freshly created hosted sessions that haven't flushed transcript.jsonl yet
    if let Some(meta_obj) = global_meta.as_object() {
        for (id, meta) in meta_obj {
            if seen.contains(id) {
                continue;
            }
            let hosted = meta.get("hosted").and_then(|v| v.as_bool()).unwrap_or(false);
            let is_running = running_ids.contains(id);
            if !hosted && !is_running {
                continue;
            }
            let name = meta
                .get("name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("New session")
                .to_string();
            let cwd = meta
                .get("cwd")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let sent_at = meta.get("sentAt").and_then(|v| v.as_u64()).unwrap_or(0);
            if let Some(ref ql) = q_lower {
                let hay = format!("{} {} {}", id.to_lowercase(), name.to_lowercase(), cwd.to_lowercase());
                if !hay.contains(ql) {
                    continue;
                }
            }
            rows.push(SessionRow {
                id: id.clone(),
                name,
                cwd,
                created_at: sent_at,
                updated_at: sent_at,
                size: 0,
                live: is_running,
                live_pids: Vec::new(),
                running: is_running,
                queued: queued_counts.get(id).copied().unwrap_or(0),
                source: "harness".into(),
                client: "omega".into(),
            });
        }
    }

    rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    let total = rows.len();
    if limit > 0 && rows.len() > limit {
        rows.truncate(limit);
    }

    json!({
        "sessions": rows,
        "total": total
    })
}

/// Clean internal `<SYSTEM_MESSAGE>...</SYSTEM_MESSAGE>` XML into a concise human-readable notice.
pub fn format_system_message(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some(start) = s.find("<SYSTEM_MESSAGE>") {
        let after = &s[start + "<SYSTEM_MESSAGE>".len()..];
        s = after
            .find("</SYSTEM_MESSAGE>")
            .map(|end| after[..end].trim())
            .unwrap_or_else(|| after.trim());
    }
    if let Some(cidx) = s.find("content=") {
        let extracted = s[cidx + "content=".len()..].trim();
        if !extracted.is_empty() {
            return trim_str(&format!("System: {}", extracted.lines().next().unwrap_or(extracted).trim()));
        }
    }
    let first = s
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if first.is_empty() {
        String::new()
    } else {
        trim_str(&format!("System: {first}"))
    }
}

/// Convert a single Antigravity `transcript.jsonl` line into normalized UI events.
pub fn normalize_transcript_line(line: &str, line_idx: usize) -> Vec<Value> {
    let mut pending = VecDeque::new();
    normalize_transcript_line_with_pending(line, line_idx, &mut pending)
}

fn normalize_transcript_line_with_pending(
    line: &str,
    line_idx: usize,
    pending_tools: &mut VecDeque<(String, String)>,
) -> Vec<Value> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    let step_idx = v
        .get("step_index")
        .and_then(|s| s.as_str().and_then(|n| n.parse::<usize>().ok()).or_else(|| s.as_u64().map(|n| n as usize)))
        .unwrap_or(line_idx);
    let ts = v
        .get("created_at")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .to_string();
    let kind = v.get("type").and_then(|s| s.as_str()).unwrap_or("");

    let mut out = Vec::new();
    match kind {
        "USER_INPUT" => {
            let raw = v.get("content").and_then(|c| c.as_str()).unwrap_or("");
            let content = trim_str(&extract_user_request(raw));
            if !content.is_empty() {
                out.push(json!({
                    "id": format!("tr-{step_idx}-user"),
                    "type": "user.message",
                    "timestamp": ts,
                    "data": { "content": content }
                }));
            }
        }
        "PLANNER_RESPONSE" => {
            let model = v.get("model").and_then(|m| m.as_str()).unwrap_or("");
            let content = trim_str(v.get("content").and_then(|c| c.as_str()).unwrap_or("").trim());
            let thinking = trim_str(v.get("thinking").and_then(|c| c.as_str()).unwrap_or("").trim());
            let tool_calls = v.get("tool_calls").and_then(|t| t.as_array());

            if let Some(calls) = tool_calls {
                for (ti, tc) in calls.iter().enumerate() {
                    let tname = tc
                        .get("name")
                        .and_then(|s| s.as_str())
                        .unwrap_or("tool");
                    let targs = tc
                        .get("arguments")
                        .map(|a| trim_str(&a.to_string()))
                        .unwrap_or_default();
                    let call_id = tc
                        .get("id")
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("tc-{step_idx}-{ti}"));
                    pending_tools.push_back((call_id.clone(), tname.to_string()));
                    out.push(json!({
                        "id": format!("tr-{step_idx}-tool-{ti}"),
                        "type": "tool.execution_start",
                        "timestamp": ts,
                        "data": {
                            "toolCallId": call_id,
                            "toolName": tname,
                            "arguments": targs
                        }
                    }));
                }
            }

            // Only emit an assistant bubble when there is visible assistant text (avoid blank bubbles on tool-only steps)
            if !content.is_empty() {
                out.push(json!({
                    "id": format!("tr-{step_idx}-asst"),
                    "type": "assistant.message",
                    "timestamp": ts,
                    "data": {
                        "content": content,
                        "thinking": thinking,
                        "model": model
                    }
                }));
            }

            let in_tok = parse_u64_field(v.get("input_tokens"));
            let out_tok = parse_u64_field(v.get("output_tokens"));
            let cache_tok = parse_u64_field(v.get("cache_read_tokens"));
            if in_tok > 0 || out_tok > 0 || cache_tok > 0 {
                out.push(json!({
                    "id": format!("tr-{step_idx}-usage"),
                    "type": "session.usage_checkpoint",
                    "timestamp": ts,
                    "data": {
                        "inputTokens": in_tok,
                        "outputTokens": out_tok,
                        "cacheReadTokens": cache_tok,
                        "totalTokens": in_tok + out_tok,
                        "model": model
                    }
                }));
            }
        }
        "GENERIC" => {
            let content = trim_str(v.get("content").and_then(|c| c.as_str()).unwrap_or(""));
            if !content.is_empty() {
                let (call_id, tool_name) = pending_tools
                    .pop_front()
                    .unwrap_or_else(|| (format!("tr-gen-{step_idx}"), "tool".to_string()));
                out.push(json!({
                    "id": format!("tr-{step_idx}-gen"),
                    "type": "tool.execution_complete",
                    "timestamp": ts,
                    "data": {
                        "toolCallId": call_id,
                        "toolName": tool_name,
                        "output": content,
                        "ok": !content.to_lowercase().contains("error:")
                    }
                }));
            }
        }
        "SYSTEM_MESSAGE" => {
            let raw = v.get("content").and_then(|c| c.as_str()).unwrap_or("");
            let content = format_system_message(raw);
            if !content.is_empty() {
                out.push(json!({
                    "id": format!("tr-{step_idx}-sys"),
                    "type": "system.notification",
                    "timestamp": ts,
                    "data": { "content": content }
                }));
            }
        }
        _ => {}
    }
    out
}

fn parse_u64_field(v: Option<&Value>) -> u64 {
    match v {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

/// Windowed reader for `transcript.jsonl` (03 §3.3 `read_events`: last 6 MB initial tail or `before` chunk).
pub fn read_events(
    session_id: &str,
    offset: Option<u64>,
    before: Option<u64>,
    max_bytes: Option<u64>,
) -> Value {
    let path = transcript_path(session_id);
    let Ok(mut f) = File::open(&path) else {
        return json!({
            "offset": 0,
            "start": 0,
            "size": 0,
            "events": [],
            "truncated": false
        });
    };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let cap = max_bytes.unwrap_or(INITIAL_TAIL_BYTES).max(4096);

    let (mut start, end) = if let Some(b) = before {
        let e = b.min(size);
        let s = e.saturating_sub(cap);
        (s, e)
    } else if let Some(off) = offset {
        let s = off.min(size);
        let e = (s + cap).min(size);
        (s, e)
    } else {
        let s = size.saturating_sub(cap);
        (s, size)
    };

    if start >= end {
        return json!({
            "offset": end,
            "start": start,
            "size": size,
            "events": [],
            "truncated": start > 0
        });
    }

    let len = (end - start) as usize;
    let mut buf = vec![0u8; len];
    if f.seek(SeekFrom::Start(start)).is_err() || f.read_exact(&mut buf).is_err() {
        return json!({
            "offset": start,
            "start": start,
            "size": size,
            "events": [],
            "truncated": start > 0
        });
    }

    // Align to line boundary if we started mid-file
    let mut slice: &[u8] = &buf;
    if start > 0 {
        if let Some(pos) = slice.iter().position(|&b| b == b'\n') {
            start += (pos + 1) as u64;
            slice = &slice[pos + 1..];
        }
    }

    // Drop incomplete trailing line unless at EOF
    let mut consumed = slice.len();
    if end < size {
        if let Some(pos) = slice.iter().rposition(|&b| b == b'\n') {
            consumed = pos + 1;
        }
    }
    let text = String::from_utf8_lossy(&slice[..consumed]);
    let mut events = Vec::new();
    let mut pending_tools: VecDeque<(String, String)> = VecDeque::new();
    for (idx, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        events.extend(normalize_transcript_line_with_pending(t, idx, &mut pending_tools));
    }

    json!({
        "offset": start + consumed as u64,
        "start": start,
        "size": size,
        "events": events,
        "truncated": start > 0
    })
}

/// Full-text search across Antigravity transcripts (SES-12).
pub fn search_sessions(
    query: &str,
    role_filter: Option<&str>,
    global_meta: &Value,
    max_sessions: usize,
) -> Vec<SearchHit> {
    let words: Vec<String> = query
        .split_whitespace()
        .map(|w| w.trim_matches('"').to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return Vec::new();
    }

    let dir = brain_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut candidates: Vec<(u64, String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_dir() {
                return None;
            }
            let id = p.file_name()?.to_str()?.to_string();
            let tr = p.join(".system_generated").join("logs").join("transcript.jsonl");
            if !tr.is_file() {
                return None;
            }
            Some((file_mtime_ms(&tr), id, tr))
        })
        .collect();
    candidates.sort_by(|a, b| b.0.cmp(&a.0));

    let mut hits = Vec::new();
    for (_, id, tr) in candidates {
        if hits.len() >= max_sessions {
            break;
        }
        let Ok(raw) = fs::read_to_string(&tr) else {
            continue;
        };
        let mut snippets = Vec::new();
        for (idx, line) in raw.lines().enumerate() {
            if snippets.len() >= 5 {
                break;
            }
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let t = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
            let (role, text) = match t {
                "USER_INPUT" => (
                    "you",
                    extract_user_request(v.get("content").and_then(|c| c.as_str()).unwrap_or("")),
                ),
                "PLANNER_RESPONSE" => (
                    "agent",
                    v.get("content").and_then(|c| c.as_str()).unwrap_or("").to_string(),
                ),
                _ => continue,
            };
            if let Some(rf) = role_filter {
                if !rf.is_empty() && rf != "all" && rf != role {
                    continue;
                }
            }
            let low = text.to_lowercase();
            if words.iter().all(|w| low.contains(w)) {
                let first_pos = low.find(&words[0]).unwrap_or(0);
                let byte_start = floor_char_boundary(&text, first_pos.saturating_sub(45));
                let byte_end = ceil_char_boundary(&text, (first_pos + 120).min(text.len()));
                let snip = text[byte_start..byte_end].replace('\n', " ");
                snippets.push(SearchSnippet {
                    role: role.to_string(),
                    step: idx,
                    snippet: snip,
                    created_at: v
                        .get("created_at")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_string(),
                });
            }
        }
        if !snippets.is_empty() {
            let name = global_meta
                .get(&id)
                .and_then(|m| m.get("name"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| peek_first_label(&tr))
                .unwrap_or_else(|| id.clone());
            hits.push(SearchHit {
                id,
                name,
                matches: snippets,
            });
        }
    }
    hits
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn ceil_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ses_10_extracts_user_request_and_normalizes_transcript_lines() {
        let user_line = r#"{"step_index":"0","type":"USER_INPUT","created_at":"2026-12-08T10:00:00Z","content":"<USER_REQUEST>\nhello world\n</USER_REQUEST>\n<ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>"}"#;
        let evs = normalize_transcript_line(user_line, 0);
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0]["type"], "user.message");
        assert_eq!(evs[0]["data"]["content"], "hello world");

        let asst_line = r#"{"step_index":"1","type":"PLANNER_RESPONSE","created_at":"2026-12-08T10:00:02Z","model":"gemini-4-neon-high","input_tokens":"1200","cache_read_tokens":"800","output_tokens":"42","content":"Done!","tool_calls":[{"id":"c1","name":"run_command","arguments":{"cmd":"dir"}}]}"#;
        let evs2 = normalize_transcript_line(asst_line, 1);
        assert_eq!(evs2.len(), 3);
        assert_eq!(evs2[0]["type"], "tool.execution_start");
        assert_eq!(evs2[1]["type"], "assistant.message");
        assert_eq!(evs2[2]["type"], "session.usage_checkpoint");
        assert_eq!(evs2[2]["data"]["cacheReadTokens"], 800);
    }
}
