use crate::config::agy_home;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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

/// Optional secondary brain directory for Antigravity Desktop App conversations
/// (`~\.gemini\antigravity\brain`, overridable via `SH_TEST_APP_BRAIN_DIR`).
/// Skipped when `SH_TEST_BRAIN_DIR` is set unless `SH_TEST_APP_BRAIN_DIR` is also set
/// so unit tests stay isolated from real user data.
pub fn app_brain_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("SH_TEST_APP_BRAIN_DIR") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if std::env::var("SH_TEST_BRAIN_DIR")
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
    {
        return None;
    }
    Some(agy_home().join("antigravity").join("brain"))
}

/// All configured session brain roots in priority order: `(path, source, client)`.
pub fn brain_dirs() -> Vec<(PathBuf, &'static str, &'static str)> {
    let mut dirs = vec![(brain_dir(), "cli", "agy")];
    if let Some(app_dir) = app_brain_dir() {
        dirs.push((app_dir, "app", "antigravity"));
    }
    dirs
}

/// Locate the brain folder for `session_id` across all roots (CLI root has priority).
pub fn resolve_session_dir(session_id: &str) -> Option<PathBuf> {
    let trimmed = session_id.trim();
    if trimmed.is_empty() {
        return None;
    }
    for (root, _, _) in brain_dirs() {
        let candidate = root.join(trimmed);
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

/// Transcript path strictly inside the primary CLI brain directory (`agy` resumable only).
pub fn cli_transcript_path(session_id: &str) -> PathBuf {
    brain_dir()
        .join(session_id)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl")
}

/// Transcript path resolved across all brain roots (CLI first, then Desktop App).
pub fn transcript_path(session_id: &str) -> PathBuf {
    if let Some(dir) = resolve_session_dir(session_id) {
        let tr = dir
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        if tr.is_file() {
            return tr;
        }
    }
    cli_transcript_path(session_id)
}

pub fn transcript_mtime_ms(session_id: &str) -> Option<u64> {
    let meta = fs::metadata(transcript_path(session_id)).ok()?;
    let modified = meta.modified().ok()?;
    let dur = modified.duration_since(UNIX_EPOCH).ok()?;
    Some(dur.as_millis() as u64)
}

/// Return `(byte_len, mtime_ms)` of `transcript.jsonl` for external-write detection (1A).
pub fn transcript_len_and_mtime_ms(session_id: &str) -> Option<(u64, u64)> {
    let meta = fs::metadata(transcript_path(session_id)).ok()?;
    let len = meta.len();
    let modified = meta.modified().ok()?;
    let dur = modified.duration_since(UNIX_EPOCH).ok()?;
    Some((len, dur.as_millis() as u64))
}

pub fn agy_cli_dir() -> PathBuf {
    if let Ok(p) = std::env::var("SH_TEST_BRAIN_DIR") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            let pb = PathBuf::from(trimmed);
            if let Some(parent) = pb.parent() {
                return parent.to_path_buf();
            }
        }
    }
    agy_home().join("antigravity-cli")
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

    let mut rows: Vec<SessionRow> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for (dir, root_source, root_client) in brain_dirs() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let Some(id) = p.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
                continue;
            };
            if seen.contains(&id) {
                continue;
            }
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
            let hosted = root_source == "cli"
                && meta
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
            let is_running = root_source == "cli" && running_ids.contains(&id);
            let q_cnt = if root_source == "cli" {
                queued_counts.get(&id).copied().unwrap_or(0)
            } else {
                0
            };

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
                source: if hosted {
                    "harness".into()
                } else {
                    root_source.into()
                },
                client: if hosted {
                    "omega".into()
                } else {
                    root_client.into()
                },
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
    normalize_transcript_line_with_pending(line, line_idx, line_idx as u64, &mut pending)
}

fn normalize_transcript_line_with_pending(
    line: &str,
    line_idx: usize,
    line_offset: u64,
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
                    "id": format!("tr-{line_offset}-{step_idx}-user"),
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
                        .unwrap_or_else(|| format!("tc-{line_offset}-{step_idx}-{ti}"));
                    pending_tools.push_back((call_id.clone(), tname.to_string()));
                    out.push(json!({
                        "id": format!("tr-{line_offset}-{step_idx}-tool-{ti}"),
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
                    "id": format!("tr-{line_offset}-{step_idx}-asst"),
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
                    "id": format!("tr-{line_offset}-{step_idx}-usage"),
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
                    .unwrap_or_else(|| (format!("tr-gen-{line_offset}-{step_idx}"), "tool".to_string()));
                out.push(json!({
                    "id": format!("tr-{line_offset}-{step_idx}-gen"),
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
                    "id": format!("tr-{line_offset}-{step_idx}-sys"),
                    "type": "system.notification",
                    "timestamp": ts,
                    "data": { "content": content }
                }));
            }
        }
        "ERROR_MESSAGE" => {
            let err_msg = v
                .get("error")
                .and_then(|e| e.as_str())
                .or_else(|| v.get("content").and_then(|c| c.as_str()))
                .unwrap_or("")
                .trim();
            let code = v
                .get("error_code")
                .and_then(|c| {
                    c.as_str()
                        .map(|s| s.trim().to_string())
                        .or_else(|| c.as_i64().map(|n| n.to_string()))
                })
                .filter(|s| !s.is_empty());
            let content = match (code, err_msg.is_empty()) {
                (Some(c), false) => format!("Error ({c}): {err_msg}"),
                (Some(c), true) => format!("Error ({c})"),
                (None, false) => format!("Error: {err_msg}"),
                (None, true) => String::new(),
            };
            if !content.is_empty() {
                out.push(json!({
                    "id": format!("tr-{line_offset}-{step_idx}-err"),
                    "type": "system.notification",
                    "timestamp": ts,
                    "data": { "content": trim_str(&content) }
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
    let raw_slice = &slice[..consumed];
    let mut events = Vec::new();
    let mut pending_tools: VecDeque<(String, String)> = VecDeque::new();
    let mut prev_step: Option<usize> = None;
    let mut rel_pos: usize = 0;
    let mut idx: usize = 0;
    for chunk in raw_slice.split(|&b| b == b'\n') {
        let line_byte_offset = start + rel_pos as u64;
        rel_pos += chunk.len() + 1;
        let line = String::from_utf8_lossy(chunk);
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(t) {
            if let Some(cur_step) = v.get("step_index").and_then(|s| {
                s.as_str()
                    .and_then(|n| n.parse::<usize>().ok())
                    .or_else(|| s.as_u64().map(|n| n as usize))
            }) {
                if let Some(prev) = prev_step {
                    if cur_step <= prev {
                        let ts = v
                            .get("created_at")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string();
                        events.push(json!({
                            "id": format!("tr-{line_byte_offset}-fork-{prev}-{cur_step}"),
                            "type": "system.notification",
                            "timestamp": ts,
                            "data": {
                                "content": format!(
                                    "Transcript branch detected: step reset {prev} \u{2192} {cur_step} (written concurrently by another client)."
                                )
                            }
                        }));
                    }
                }
                prev_step = Some(cur_step);
            }
        }
        events.extend(normalize_transcript_line_with_pending(
            t,
            idx,
            line_byte_offset,
            &mut pending_tools,
        ));
        idx += 1;
    }

    json!({
        "offset": start + consumed as u64,
        "start": start,
        "size": size,
        "events": events,
        "truncated": start > 0
    })
}

/// Inspect active external `agy.exe` processes and Omega TUI terminal tabs to report
/// which conversation IDs are currently open outside Omega's ACP pool (Items 1C & 3).
pub fn detect_external_agy_locks(own_acp_pids: &[u32]) -> HashMap<String, Value> {
    let mut locks: HashMap<String, Value> = HashMap::new();

    // 1. Conversations opened via Omega's own "Resume in TUI" ConPTY tabs
    let mut tui_pids: HashSet<u32> = HashSet::new();
    for term in crate::pty::pty_list() {
        let pid = term.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        if pid > 0 {
            tui_pids.insert(pid);
        }
        if let Some(cid) = term
            .get("sessionId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        {
            locks.insert(
                cid.to_string(),
                json!({
                    "locked": true,
                    "source": "tui-tab",
                    "pids": if pid > 0 { vec![pid] } else { Vec::<u32>::new() }
                }),
            );
        }
    }

    // 2. Enumerate live external `agy.exe` processes (excluding Omega's own ACP pool & TUI parents)
    let own_set: HashSet<u32> = own_acp_pids.iter().copied().collect();
    let ext_procs = list_external_agy_processes(&own_set, &tui_pids);
    if ext_procs.is_empty() {
        return locks;
    }

    let ext_pids: Vec<u32> = ext_procs.iter().map(|(pid, _)| *pid).collect();
    let earliest_start_ms = ext_procs
        .iter()
        .filter_map(|(_, start)| *start)
        .min()
        .unwrap_or(0);

    let cli_dir = agy_cli_dir();
    let presence_dir = cli_dir.join("presence");

    // 2a. Probe `presence/<cid>.lock` OS file sharing locks (exact lock check)
    let mut recent_presence: HashMap<String, u64> = HashMap::new();
    if let Ok(entries) = fs::read_dir(&presence_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("lock") {
                continue;
            }
            let Some(cid) = p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string()) else {
                continue;
            };
            if locks.contains_key(&cid) {
                continue;
            }
            if is_file_held_by_another_process(&p) {
                locks.insert(
                    cid,
                    json!({
                        "locked": true,
                        "source": "external-cli",
                        "pids": ext_pids,
                        "reason": "presence-lock"
                    }),
                );
                continue;
            }
            let mt = file_mtime_ms(&p);
            if mt > 0 {
                recent_presence.insert(cid, mt);
            }
        }
    }

    // 2b. Cross-check `history.jsonl` tail for active external CLI conversations when
    // `presence/<cid>.lock` is used as a timestamp marker rather than an exclusive handle lock.
    let history_path = cli_dir.join("history.jsonl");
    let active_from_history = active_conversations_from_history(&history_path, earliest_start_ms);
    for cid in active_from_history {
        if locks.contains_key(&cid) {
            continue;
        }
        // Require either presence file touched around/after process launch OR transcript activity after launch
        let pres_mt = recent_presence.get(&cid).copied().unwrap_or(0);
        let tr_mt = transcript_mtime_ms(&cid).unwrap_or(0);
        let floor = earliest_start_ms.saturating_sub(15_000);
        if earliest_start_ms == 0 || pres_mt >= floor || tr_mt >= floor {
            locks.insert(
                cid,
                json!({
                    "locked": true,
                    "source": "external-cli",
                    "pids": ext_pids,
                    "reason": "cli-history"
                }),
            );
        }
    }

    locks
}

/// Parse the tail of Antigravity CLI's `history.jsonl` to find conversation IDs whose latest
/// interactive CLI event is not `/quit` and occurred within the active CLI session window.
pub fn active_conversations_from_history(history_path: &Path, earliest_proc_start_ms: u64) -> Vec<String> {
    let Ok(mut f) = File::open(history_path) else {
        return Vec::new();
    };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let read_len = size.min(128 * 1024) as usize;
    if read_len == 0 {
        return Vec::new();
    }
    let start = size.saturating_sub(read_len as u64);
    if f.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut buf = vec![0u8; read_len];
    if f.read_exact(&mut buf).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&buf);
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let cutoff = if earliest_proc_start_ms > 0 {
        earliest_proc_start_ms.saturating_sub(60_000)
    } else {
        now_ms.saturating_sub(12 * 3_600 * 1000)
    };

    // Track latest (timestamp, is_quit) per conversationId
    let mut latest: HashMap<String, (u64, bool)> = HashMap::new();
    for line in text.lines() {
        let t = line.trim();
        if !t.starts_with('{') {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(t) else {
            continue;
        };
        let Some(cid) = v
            .get("conversationId")
            .and_then(|s| s.as_str())
            .filter(|s| !s.trim().is_empty())
        else {
            continue;
        };
        let ts = v.get("timestamp").and_then(|n| n.as_u64()).unwrap_or(0);
        let disp = v.get("display").and_then(|s| s.as_str()).unwrap_or("").trim();
        let is_quit = disp.eq_ignore_ascii_case("/quit") || disp.eq_ignore_ascii_case("/exit");
        let entry = latest.entry(cid.to_string()).or_insert((0, false));
        if ts >= entry.0 {
            *entry = (ts, is_quit);
        }
    }

    latest
        .into_iter()
        .filter(|(_, (ts, is_quit))| !*is_quit && *ts >= cutoff)
        .map(|(cid, _)| cid)
        .collect()
}

#[cfg(windows)]
fn is_file_held_by_another_process(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION,
        GENERIC_READ, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING,
    };

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    unsafe {
        let h = CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            0, // FILE_SHARE_NONE: fails with ERROR_SHARING_VIOLATION if any process holds a handle
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            let err = GetLastError();
            return err == ERROR_SHARING_VIOLATION || err == ERROR_LOCK_VIOLATION;
        }
        CloseHandle(h);
        false
    }
}

#[cfg(unix)]
fn is_file_held_by_another_process(path: &Path) -> bool {
    let Ok(out) = std::process::Command::new("lsof")
        .args(["-t", "--"])
        .arg(path)
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let my_pid = std::process::id();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse::<u32>().ok())
        .any(|p| p != my_pid)
}

#[cfg(all(not(windows), not(unix)))]
fn is_file_held_by_another_process(_path: &Path) -> bool {
    false
}

#[cfg(windows)]
fn list_external_agy_processes(
    own_acp_pids: &HashSet<u32>,
    tui_parent_pids: &HashSet<u32>,
) -> Vec<(u32, Option<u64>)> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let my_pid = std::process::id();
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if name.eq_ignore_ascii_case("agy.exe") {
                    let pid = entry.th32ProcessID;
                    let ppid = entry.th32ParentProcessID;
                    if !own_acp_pids.contains(&pid)
                        && ppid != my_pid
                        && !tui_parent_pids.contains(&pid)
                        && !tui_parent_pids.contains(&ppid)
                    {
                        let start_ms = {
                            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                            if !h.is_null() {
                                let mut create: FILETIME = std::mem::zeroed();
                                let mut exit: FILETIME = std::mem::zeroed();
                                let mut kernel: FILETIME = std::mem::zeroed();
                                let mut user: FILETIME = std::mem::zeroed();
                                let ok = GetProcessTimes(h, &mut create, &mut exit, &mut kernel, &mut user);
                                CloseHandle(h);
                                if ok != 0 {
                                    let ticks = ((create.dwHighDateTime as u64) << 32)
                                        | (create.dwLowDateTime as u64);
                                    // Windows FILETIME epoch (1601-01-01) -> Unix epoch (1970-01-01)
                                    const EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
                                    ticks.checked_sub(EPOCH_DIFF_100NS).map(|d| d / 10_000)
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        };
                        out.push((pid, start_ms));
                    }
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

#[cfg(unix)]
fn list_external_agy_processes(
    own_acp_pids: &HashSet<u32>,
    tui_parent_pids: &HashSet<u32>,
) -> Vec<(u32, Option<u64>)> {
    let Ok(out) = std::process::Command::new("ps")
        .args(["-axo", "pid=,ppid=,comm="])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let my_pid = std::process::id();
    let mut res = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut parts = line.split_whitespace();
        let Some(pid_s) = parts.next() else { continue };
        let Some(ppid_s) = parts.next() else { continue };
        let Some(comm) = parts.next() else { continue };
        let base = comm.rsplit('/').next().unwrap_or(comm);
        if base == "agy" {
            if let (Ok(pid), Ok(ppid)) = (pid_s.parse::<u32>(), ppid_s.parse::<u32>()) {
                if pid != my_pid
                    && !own_acp_pids.contains(&pid)
                    && ppid != my_pid
                    && !tui_parent_pids.contains(&pid)
                    && !tui_parent_pids.contains(&ppid)
                {
                    res.push((pid, None));
                }
            }
        }
    }
    res
}

#[cfg(all(not(windows), not(unix)))]
fn list_external_agy_processes(
    _own_acp_pids: &HashSet<u32>,
    _tui_parent_pids: &HashSet<u32>,
) -> Vec<(u32, Option<u64>)> {
    Vec::new()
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

    let mut seen: HashSet<String> = HashSet::new();
    let mut candidates: Vec<(u64, String, PathBuf)> = Vec::new();
    for (dir, _, _) in brain_dirs() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let Some(id) = p.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
                continue;
            };
            if seen.contains(&id) {
                continue;
            }
            let tr = p.join(".system_generated").join("logs").join("transcript.jsonl");
            if !tr.is_file() {
                continue;
            }
            seen.insert(id.clone());
            candidates.push((file_mtime_ms(&tr), id, tr));
        }
    }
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

    #[test]
    fn duplicate_step_indices_have_distinct_ids_and_emit_branch_notice() {
        let root = std::env::temp_dir().join(format!(
            "omega-fork-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let cid = "test-fork-session";
        let logs = root.join(cid).join(".system_generated").join("logs");
        fs::create_dir_all(&logs).unwrap();
        let tr = logs.join("transcript.jsonl");
        let lines = [
            r#"{"step_index":263,"type":"USER_INPUT","created_at":"2026-12-19T02:14:11Z","content":"<USER_REQUEST>\nfirst branch\n</USER_REQUEST>"}"#,
            r#"{"step_index":281,"type":"PLANNER_RESPONSE","created_at":"2026-12-19T02:15:42Z","content":"first reply"}"#,
            r#"{"step_index":263,"type":"USER_INPUT","created_at":"2026-12-19T02:21:36Z","content":"<USER_REQUEST>\nsecond branch\n</USER_REQUEST>"}"#,
        ]
        .join("\n");
        fs::write(&tr, lines).unwrap();

        std::env::set_var("SH_TEST_BRAIN_DIR", &root);
        let res = read_events(cid, None, None, None);
        std::env::remove_var("SH_TEST_BRAIN_DIR");
        let _ = fs::remove_dir_all(&root);

        let evs = res["events"].as_array().unwrap();
        let user_msgs: Vec<&Value> = evs.iter().filter(|e| e["type"] == "user.message").collect();
        assert_eq!(user_msgs.len(), 2, "both duplicated step 263 user messages must be kept");
        assert_ne!(user_msgs[0]["id"], user_msgs[1]["id"], "IDs must differ by byte offset");
        assert!(
            evs.iter().any(|e| {
                e["type"] == "system.notification"
                    && e["data"]["content"]
                        .as_str()
                        .unwrap_or("")
                        .contains("281 \u{2192} 263")
            }),
            "must emit a branch detected notification on step reset"
        );
    }

    #[test]
    fn active_conversations_from_history_excludes_quit_sessions() {
        let p = std::env::temp_dir().join(format!(
            "omega-hist-test-{}.jsonl",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let body = format!(
            "{}\n{}\n{}\n",
            json!({"display":"hello","timestamp": now_ms - 5000,"conversationId":"cid-active"}),
            json!({"display":"hi","timestamp": now_ms - 6000,"conversationId":"cid-closed"}),
            json!({"display":"/quit","timestamp": now_ms - 2000,"conversationId":"cid-closed"})
        );
        fs::write(&p, body).unwrap();
        let active = active_conversations_from_history(&p, now_ms - 10_000);
        let _ = fs::remove_file(&p);
        assert!(active.contains(&"cid-active".to_string()));
        assert!(!active.contains(&"cid-closed".to_string()));
    }

    #[test]
    fn normalizes_error_message_to_system_notification() {
        let line = r#"{"step_index":5,"type":"ERROR_MESSAGE","created_at":"2026-12-21T10:15:00Z","error":"quota exceeded","error_code":"RESOURCE_EXHAUSTED"}"#;
        let evs = normalize_transcript_line(line, 5);
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0]["type"], "system.notification");
        assert_eq!(
            evs[0]["data"]["content"],
            "Error (RESOURCE_EXHAUSTED): quota exceeded"
        );
    }

    #[test]
    fn multi_root_lists_app_sessions_and_prefers_cli_on_collision() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let cli_root = std::env::temp_dir().join(format!("omega-cli-brain-{stamp}"));
        let app_root = std::env::temp_dir().join(format!("omega-app-brain-{stamp}"));

        let write_session = |root: &Path, id: &str, prompt: &str| {
            let logs = root.join(id).join(".system_generated").join("logs");
            fs::create_dir_all(&logs).unwrap();
            let tr = logs.join("transcript.jsonl");
            let line = json!({
                "step_index": 0,
                "type": "USER_INPUT",
                "created_at": "2026-12-21T10:00:00Z",
                "content": format!("<USER_REQUEST>\n{prompt}\n</USER_REQUEST>")
            });
            fs::write(&tr, format!("{line}\n")).unwrap();
        };

        write_session(&cli_root, "shared-id", "from cli");
        write_session(&app_root, "shared-id", "from app");
        write_session(&app_root, "app-only-id", "desktop app chat");

        std::env::set_var("SH_TEST_BRAIN_DIR", &cli_root);
        std::env::set_var("SH_TEST_APP_BRAIN_DIR", &app_root);

        let listed = list_sessions(
            &json!({}),
            &json!({}),
            &HashSet::new(),
            &HashMap::new(),
            50,
            &HashSet::new(),
            None,
        );
        let app_tr = transcript_path("app-only-id");
        let app_cli_tr = cli_transcript_path("app-only-id");
        let app_evs = read_events("app-only-id", None, None, None);
        let search_hits = search_sessions("desktop app", None, &json!({}), 10);

        std::env::remove_var("SH_TEST_BRAIN_DIR");
        std::env::remove_var("SH_TEST_APP_BRAIN_DIR");
        let _ = fs::remove_dir_all(&cli_root);
        let _ = fs::remove_dir_all(&app_root);

        let rows = listed["sessions"].as_array().unwrap();
        assert_eq!(rows.len(), 2);

        let shared = rows.iter().find(|r| r["id"] == "shared-id").unwrap();
        assert_eq!(shared["source"], "cli");
        assert_eq!(shared["client"], "agy");
        assert_eq!(shared["name"], "from cli");

        let app_row = rows.iter().find(|r| r["id"] == "app-only-id").unwrap();
        assert_eq!(app_row["source"], "app");
        assert_eq!(app_row["client"], "antigravity");
        assert_eq!(app_row["name"], "desktop app chat");

        assert!(app_tr.ends_with(Path::new("app-only-id").join(".system_generated").join("logs").join("transcript.jsonl")));
        assert!(app_cli_tr.starts_with(&cli_root));
        assert!(!app_cli_tr.exists());

        let evs = app_evs["events"].as_array().unwrap();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0]["data"]["content"], "desktop app chat");

        assert_eq!(search_hits.len(), 1);
        assert_eq!(search_hits[0].id, "app-only-id");
    }
}
