//! `omega-ask.exe` — mid-turn user-question, cooperative inbox, and detached relay CLI (`03 §6.3`, `ASK-01..13`, `INB-01`, `RLY-01`).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEFAULT_SLICE_SECS: u64 = 255;
const DEFAULT_SLICE_STOP_SECS: u64 = 90 * 60;
const PARK_GRACE_MS: u64 = 10 * 60 * 1000;
const MAX_FILE_BYTES: usize = 64 * 1024;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn gen_rid() -> String {
    let mut x = now_ms() ^ ((process::id() as u64) << 16) ^ 0x9e37_79b9_7f4a_7c15;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    let mixed = x.wrapping_mul(0x2545_f491_4f6c_dd1d);
    format!("{:012x}", mixed & 0xffff_ffff_ffff)
}

fn is_valid_rid(rid: &str) -> bool {
    (6..=40).contains(&rid.len()) && rid.chars().all(|c| c.is_ascii_alphanumeric())
}

fn sanitize_id(id: &str) -> String {
    let clean: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    if clean.is_empty() {
        "unknown".to_string()
    } else {
        clean
    }
}

fn resolve_sid(ask_dir: &Path, raw_sid: &str) -> String {
    if raw_sid.starts_with("acp-") {
        let map_path = ask_dir.join(format!("{raw_sid}.sid"));
        if let Ok(real) = fs::read_to_string(&map_path) {
            let t = real.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    raw_sid.to_string()
}

fn read_question_file(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(format!("Question file exceeds 64 KB limit ({} bytes).", bytes.len()));
    }
    if bytes.is_empty() {
        return Err("Question file is empty.".to_string());
    }
    let text = if bytes.starts_with(&[0xFF, 0xFE]) {
        // UTF-16 LE BOM
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&u16s).map_err(|_| "Invalid UTF-16 LE question file.".to_string())?
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        // UTF-16 BE BOM
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&u16s).map_err(|_| "Invalid UTF-16 BE question file.".to_string())?
    } else {
        if bytes.contains(&0) {
            return Err("Question file contains NUL bytes.".to_string());
        }
        let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
        String::from_utf8(body.to_vec()).map_err(|_| "Question file is not valid UTF-8.".to_string())?
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Question file is empty.".to_string());
    }
    Ok(trimmed.to_string())
}

fn detect_recommended(choices: &[String], explicit: Option<usize>) -> Option<usize> {
    if let Some(n) = explicit {
        if n >= 1 && n <= choices.len() {
            return Some(n);
        }
    }
    for (idx, ch) in choices.iter().enumerate() {
        let trimmed = ch
            .trim()
            .trim_end_matches(|c: char| matches!(c, '-' | '\u{2014}' | ':' | ',' | ' '));
        let low = trimmed.to_ascii_lowercase();
        if low.ends_with("(recommended)") || low.starts_with("(recommended)") {
            return Some(idx + 1);
        }
    }
    None
}

fn split_choices_arg(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.contains('\n') {
        return trimmed
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
    }
    if trimmed.contains('|') {
        return trimmed
            .split('|')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
    }
    vec![trimmed.to_string()]
}

#[derive(Debug, Default, PartialEq, Eq)]
struct ParsedAskArgs {
    from_file: Option<PathBuf>,
    description: String,
    recommend_arg: Option<usize>,
    from_name: String,
    timeout_secs: Option<u64>,
    question_and_positional: Vec<String>,
    explicit_choices: Vec<String>,
}

fn parse_ask_args(args: &[String]) -> ParsedAskArgs {
    let mut out = ParsedAskArgs::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" if i + 1 < args.len() => {
                out.from_file = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--desc" | "--description" if i + 1 < args.len() => {
                out.description = args[i + 1].trim().to_string();
                i += 2;
            }
            a if a.starts_with("--desc=") => {
                if let Some(val) = a.strip_prefix("--desc=") {
                    out.description = val.trim().to_string();
                }
                i += 1;
            }
            a if a.starts_with("--description=") => {
                if let Some(val) = a.strip_prefix("--description=") {
                    out.description = val.trim().to_string();
                }
                i += 1;
            }
            "--recommend" if i + 1 < args.len() => {
                out.recommend_arg = args[i + 1].parse::<usize>().ok();
                i += 2;
            }
            "--from" if i + 1 < args.len() => {
                out.from_name = args[i + 1].clone();
                i += 2;
            }
            "--timeout" if i + 1 < args.len() => {
                if let Ok(t) = args[i + 1].parse::<u64>() {
                    out.timeout_secs = Some(t.max(5));
                }
                i += 2;
            }
            "--choices" | "--choice" => {
                i += 1;
                while i < args.len() && !args[i].starts_with("--") {
                    out.explicit_choices.extend(split_choices_arg(&args[i]));
                    i += 1;
                }
            }
            a if a.starts_with("--choices=") => {
                if let Some(val) = a.strip_prefix("--choices=") {
                    out.explicit_choices.extend(split_choices_arg(val));
                }
                i += 1;
            }
            a if a.starts_with("--choice=") => {
                if let Some(val) = a.strip_prefix("--choice=") {
                    out.explicit_choices.extend(split_choices_arg(val));
                }
                i += 1;
            }
            _ => {
                out.question_and_positional.push(args[i].clone());
                i += 1;
            }
        }
    }
    out
}

fn atomic_write_json(path: &Path, val: &Value) -> Result<(), String> {
    let tmp = path.with_extension(format!("tmp.{}", process::id()));
    let body = serde_json::to_string(val).map_err(|e| e.to_string())?;
    fs::write(&tmp, body).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn with_lock<T, F: FnOnce() -> Result<T, String>>(lock_path: &Path, f: F) -> Result<T, String> {
    let deadline = now_ms() + 3_000;
    loop {
        match OpenOptions::new().write(true).create_new(true).open(lock_path) {
            Ok(mut lf) => {
                let _ = write!(lf, "{}", process::id());
                let res = f();
                let _ = fs::remove_file(lock_path);
                return res;
            }
            Err(_) => {
                if let Ok(meta) = fs::metadata(lock_path) {
                    if let Ok(m) = meta.modified() {
                        if m.elapsed().unwrap_or_default() > Duration::from_secs(5) {
                            let _ = fs::remove_file(lock_path);
                            continue;
                        }
                    }
                }
                if now_ms() >= deadline {
                    return Err("Timed out acquiring lock file.".to_string());
                }
                std::thread::sleep(Duration::from_millis(35));
            }
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct InboxFile {
    #[serde(default)]
    messages: Vec<InboxMsg>,
}

#[derive(Debug, Serialize, Deserialize)]
struct InboxMsg {
    id: String,
    text: String,
    created: u64,
}

fn run_inbox(ask_dir: &Path, sid: &str) -> i32 {
    let s = sanitize_id(sid);
    let path = ask_dir.join(format!("{s}.inbox.json"));
    let lock = ask_dir.join(format!("{s}.inbox.lock"));

    let msgs = match with_lock(&lock, || {
        let file: InboxFile = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        if !file.messages.is_empty() {
            let empty = InboxFile::default();
            atomic_write_json(&path, &serde_json::to_value(empty).unwrap())?;
        }
        Ok(file.messages)
    }) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("omega-ask --inbox error: {e}");
            return 1;
        }
    };

    if msgs.is_empty() {
        println!("INBOX: empty");
    } else {
        for m in msgs {
            let folded = m
                .text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
            println!("INBOX: {folded}");
        }
    }
    0
}

fn run_relay_register(
    ask_dir: &Path,
    sid: &str,
    relay_id: &str,
    status_file: &str,
    label: &str,
) -> i32 {
    if !is_valid_rid(&relay_id.replace('-', "")) {
        println!("RELAY NOT REGISTERED: invalid session id '{relay_id}'.");
        return 2;
    }
    let rec = json!({
        "relay": relay_id,
        "sid": sid,
        "statusFile": status_file,
        "name": label,
        "created": now_ms()
    });
    let p = ask_dir.join(format!("{}.relay.json", sanitize_id(relay_id)));
    if let Err(e) = atomic_write_json(&p, &rec) {
        println!("RELAY NOT REGISTERED: {e}");
        return 1;
    }

    // Update <shHome>/relay-lineage.json
    let sh_home = env::var("SH_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            env::var("USERPROFILE")
                .map(|u| PathBuf::from(u).join(".omega"))
                .unwrap_or_else(|_| PathBuf::from(".omega"))
        });
    let _ = fs::create_dir_all(&sh_home);
    let lin_path = sh_home.join("relay-lineage.json");
    let lin_lock = sh_home.join("relay-lineage.lock");
    let _ = with_lock(&lin_lock, || {
        let mut doc: Value = fs::read_to_string(&lin_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!({ "relays": {} }));
        if !doc.get("relays").map(|v| v.is_object()).unwrap_or(false) {
            doc["relays"] = json!({});
        }
        doc["relays"][relay_id] = json!({
            "parent": sid,
            "name": label,
            "registered": now_ms(),
            "notified": false
        });
        atomic_write_json(&lin_path, &doc)
    });

    println!(
        "RELAY REGISTERED: Omega Agent shows relay {} ({}). Keep checking it: `omega-ask --relay-status {} --wait 240` (initial_wait 270), with `omega-ask --inbox` between checks.",
        if label.is_empty() { relay_id } else { label },
        relay_id,
        relay_id
    );
    0
}

fn run_relay_status(relay_id: &str, wait_secs: u64) -> i32 {
    if relay_id.trim().is_empty() || relay_id.len() > 80 {
        eprintln!("Invalid relay session id.");
        return 2;
    }
    let brain_root = env::var("SH_TEST_BRAIN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            env::var("USERPROFILE")
                .map(|u| PathBuf::from(u).join(".gemini").join("antigravity-cli").join("brain"))
                .unwrap_or_else(|_| PathBuf::from(".gemini"))
        });
    let transcript = brain_root
        .join(relay_id)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl");
    if !transcript.exists() {
        println!("RELAY STATUS: EXITED - {relay_id} ({relay_id}): session not found");
        return 1;
    }

    let capped_wait = wait_secs.min(255);
    let deadline = now_ms() + capped_wait * 1000;
    loop {
        let meta = fs::metadata(&transcript).ok();
        let idle_ms = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let raw = fs::read_to_string(&transcript).unwrap_or_default();
        let has_planner = raw.contains("PLANNER_RESPONSE");
        let state = if has_planner && idle_ms > 15_000 {
            "FINISHED"
        } else if idle_ms > 600_000 {
            "STALLED"
        } else {
            "RUNNING"
        };
        if state != "RUNNING" || now_ms() >= deadline {
            println!("RELAY STATUS: {state} - {relay_id} ({relay_id})");
            if state == "RUNNING" {
                println!("NEXT: run `omega-ask --inbox` then `omega-ask --relay-status {relay_id} --wait 240`.");
            } else {
                println!("NEXT: read the relay's final answer and continue.");
            }
            return 0;
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

fn poll_for_answer(
    ask_dir: &Path,
    rid: &str,
    mut req: Value,
    slice_secs: u64,
    slice_stop_secs: u64,
) -> i32 {
    let req_path = ask_dir.join(format!("{rid}.req.json"));
    let ans_path = ask_dir.join(format!("{rid}.ans.json"));
    let closed_path = ask_dir.join("closed");

    let created_ms = req["created"].as_u64().unwrap_or_else(now_ms);
    let timeout_secs = req["timeout"].as_u64().unwrap_or(1800).max(5);
    let total_deadline = created_ms + timeout_secs * 1000;
    let slice_start = now_ms();
    let elapsed_total_secs = slice_start.saturating_sub(created_ms) / 1000;
    let slice_deadline = if elapsed_total_secs >= slice_stop_secs {
        total_deadline
    } else {
        (slice_start + slice_secs * 1000).min(total_deadline)
    };

    loop {
        if let Ok(raw) = fs::read_to_string(&ans_path) {
            let _ = fs::remove_file(&ans_path);
            let _ = fs::remove_file(&req_path);
            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                if v["skip"].as_bool().unwrap_or(false) {
                    let why = v["reason"].as_str().unwrap_or("skipped");
                    println!(
                        "NO ANSWER: {why}. Proceed on a stated assumption and say so in your final answer."
                    );
                } else {
                    let ans = v["answer"].as_str().unwrap_or("");
                    println!("USER ANSWER: {ans}");
                }
                return 0;
            }
        }

        if closed_path.exists() {
            let _ = fs::remove_file(&req_path);
            println!(
                "NO ANSWER: Omega Agent was closed. Proceed on a stated assumption and say so in your final answer."
            );
            return 0;
        }

        let now = now_ms();
        if now >= total_deadline {
            let _ = fs::remove_file(&req_path);
            let mins = (timeout_secs / 60).max(1);
            println!(
                "NO ANSWER: no reply within {mins} minute(s). Proceed on a stated assumption and say so in your final answer."
            );
            return 0;
        }

        if now >= slice_deadline {
            // Park the request (+10 min) so the single card stays open while agent keeps cache warm
            let slices = req["slices"].as_u64().unwrap_or(0) + 1;
            req["slices"] = json!(slices);
            req["parkedUntil"] = json!(now + PARK_GRACE_MS);
            let _ = atomic_write_json(&req_path, &req);
            let mins_so_far = ((now.saturating_sub(created_ms)) / 60_000).max(1);
            println!(
                "STILL WAITING: no answer yet to question {rid} ({mins_so_far} min so far); it stays open in Omega Agent. Keep waiting: run `omega-ask --wait {rid}` now."
            );
            return 0;
        }

        std::thread::sleep(Duration::from_millis(300));
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!(
            "Usage:\n  omega-ask \"question\" [choice ...] [--choices \"a\" \"b\"] [--recommend N] [--from NAME] [--timeout SECONDS]\n  omega-ask --file QUESTION.md [choice ...]\n  omega-ask --wait QUESTION-ID\n  omega-ask --inbox\n  omega-ask --relay SESSION-ID [--status-file PATH] [--name LABEL]\n  omega-ask --relay-status SESSION-ID [--wait SECONDS]"
        );
        process::exit(if args.is_empty() { 2 } else { 0 });
    }

    // `--relay-status` works outside a Omega Agent turn (`03 §6.7`)
    if args[0] == "--relay-status" {
        if args.len() < 2 {
            eprintln!("Missing SESSION-ID for --relay-status");
            process::exit(2);
        }
        let relay_id = &args[1];
        let mut wait_secs = 0u64;
        let mut i = 2;
        while i < args.len() {
            if args[i] == "--wait" && i + 1 < args.len() {
                wait_secs = args[i + 1].parse().unwrap_or(0);
                i += 2;
            } else {
                i += 1;
            }
        }
        process::exit(run_relay_status(relay_id, wait_secs));
    }

    let ask_dir = match env::var("SH_ASK_DIR") {
        Ok(d) if !d.trim().is_empty() => PathBuf::from(d),
        _ => {
            eprintln!("omega-ask must be run inside a Omega Agent turn (SH_ASK_DIR missing).");
            process::exit(2);
        }
    };
    let raw_sid = match env::var("SH_SESSION_ID") {
        Ok(s) if !s.trim().is_empty() => s,
        _ => {
            eprintln!("omega-ask must be run inside a Omega Agent turn (SH_SESSION_ID missing).");
            process::exit(2);
        }
    };
    if let Err(e) = fs::create_dir_all(&ask_dir) {
        eprintln!("Ask folder not writable ({}): {e}", ask_dir.display());
        process::exit(1);
    }
    let sid = resolve_sid(&ask_dir, &raw_sid);

    // `--inbox` (unaffected by SH_ASK_MODE)
    if args[0] == "--inbox" {
        process::exit(run_inbox(&ask_dir, &sid));
    }

    // `--relay`
    if args[0] == "--relay" {
        if args.len() < 2 {
            eprintln!("Missing SESSION-ID for --relay");
            process::exit(2);
        }
        let relay_id = args[1].clone();
        let mut status_file = String::new();
        let mut label = String::new();
        let mut i = 2;
        while i < args.len() {
            if args[i] == "--status-file" && i + 1 < args.len() {
                status_file = args[i + 1].clone();
                i += 2;
            } else if args[i] == "--name" && i + 1 < args.len() {
                label = args[i + 1].clone();
                i += 2;
            } else {
                i += 1;
            }
        }
        process::exit(run_relay_register(&ask_dir, &sid, &relay_id, &status_file, &label));
    }

    // Check SH_ASK_MODE for questions
    let ask_mode = env::var("SH_ASK_MODE").unwrap_or_else(|_| "on".to_string());
    if ask_mode.eq_ignore_ascii_case("off") {
        println!(
            "NO ANSWER: questions are switched off in Omega Agent (Settings > Engine). Proceed on a stated assumption and say so in your final answer."
        );
        process::exit(0);
    }
    if ask_mode.eq_ignore_ascii_case("unattended") {
        println!(
            "NO ANSWER: this turn runs unattended. Proceed on a stated assumption and say so in your final answer."
        );
        process::exit(0);
    }

    let slice_secs = env::var("SH_E2E_ASK_SLICE")
        .or_else(|_| env::var("SH_ASK_SLICE"))
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&v| v > 0)
        .unwrap_or(DEFAULT_SLICE_SECS);
    let slice_stop_secs = env::var("SH_ASK_SLICE_STOP")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_SLICE_STOP_SECS);

    // `--wait <rid>`
    if args[0] == "--wait" {
        if args.len() < 2 || !is_valid_rid(&args[1]) {
            eprintln!("Invalid or missing question id for --wait.");
            process::exit(2);
        }
        let rid = &args[1];
        let req_path = ask_dir.join(format!("{rid}.req.json"));
        let ans_path = ask_dir.join(format!("{rid}.ans.json"));
        if ans_path.exists() {
            let dummy = json!({"rid": rid, "created": now_ms(), "timeout": 1800});
            process::exit(poll_for_answer(&ask_dir, rid, dummy, slice_secs, slice_stop_secs));
        }
        let Ok(raw) = fs::read_to_string(&req_path) else {
            println!(
                "NO ANSWER: question {rid} was withdrawn. Proceed on a stated assumption and say so in your final answer."
            );
            process::exit(0);
        };
        let mut req: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => {
                eprintln!("Corrupt request file for {rid}.");
                process::exit(1);
            }
        };
        req["pid"] = json!(process::id());
        req["parkedUntil"] = Value::Null;
        if let Err(e) = atomic_write_json(&req_path, &req) {
            eprintln!("Could not update parked request: {e}");
            process::exit(1);
        }
        process::exit(poll_for_answer(&ask_dir, rid, req, slice_secs, slice_stop_secs));
    }

    // Parse question + choices + flags
    let parsed = parse_ask_args(&args);
    let from_file = parsed.from_file;
    let description = parsed.description;
    let recommend_arg = parsed.recommend_arg;
    let from_name = parsed.from_name;
    let default_timeout = env::var("SH_ASK_TIMEOUT")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1800)
        .max(5);
    let timeout_secs = parsed.timeout_secs.unwrap_or(default_timeout);
    let mut positional = parsed.question_and_positional;
    let explicit_choices = parsed.explicit_choices;

    let (question, mut choices) = if let Some(fp) = from_file {
        match read_question_file(&fp) {
            Ok(q) => (q, positional),
            Err(e) => {
                eprintln!("{e}");
                process::exit(2);
            }
        }
    } else {
        if positional.is_empty() || positional[0].trim().is_empty() {
            eprintln!("Missing question text.");
            process::exit(2);
        }
        let q = positional.remove(0);
        (q, positional)
    };
    choices.extend(explicit_choices);

    let recommend = detect_recommended(&choices, recommend_arg);
    let rid = gen_rid();
    let req = json!({
        "rid": rid,
        "sid": sid,
        "question": question,
        "description": description,
        "choices": choices,
        "from": from_name,
        "pid": process::id(),
        "created": now_ms(),
        "timeout": timeout_secs,
        "recommend": recommend,
        "parkedUntil": Value::Null,
        "slices": 0
    });

    let req_path = ask_dir.join(format!("{rid}.req.json"));
    if let Err(e) = atomic_write_json(&req_path, &req) {
        eprintln!("Could not write question file: {e}");
        process::exit(1);
    }

    process::exit(poll_for_answer(&ask_dir, &rid, req, slice_secs, slice_stop_secs));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_choices_flag_and_positional_and_recommended_prefix() {
        let args: Vec<String> = vec![
            "[1/14] Draft isolation?".into(),
            "--choices".into(),
            "(Recommended) In-memory map".into(),
            "Persist to workspace.json".into(),
            "Skip".into(),
            "--from".into(),
            "Planner".into(),
        ];
        let parsed = parse_ask_args(&args);
        assert_eq!(parsed.question_and_positional, vec!["[1/14] Draft isolation?"]);
        assert_eq!(
            parsed.explicit_choices,
            vec![
                "(Recommended) In-memory map",
                "Persist to workspace.json",
                "Skip",
            ]
        );
        assert_eq!(parsed.from_name, "Planner");
        assert_eq!(detect_recommended(&parsed.explicit_choices, None), Some(1));

        let piped = parse_ask_args(&["Pick one".into(), "--choices=A | B (Recommended)".into()]);
        assert_eq!(piped.explicit_choices, vec!["A", "B (Recommended)"]);
        assert_eq!(detect_recommended(&piped.explicit_choices, None), Some(2));

        let with_desc = parse_ask_args(&[
            "Choose speech engine?".into(),
            "--desc".into(),
            "WebView2 fails in Windows Tauri.".into(),
            "--choices".into(),
            "Hybrid".into(),
            "Native".into(),
        ]);
        assert_eq!(with_desc.question_and_positional, vec!["Choose speech engine?"]);
        assert_eq!(with_desc.description, "WebView2 fails in Windows Tauri.");
        assert_eq!(with_desc.explicit_choices, vec!["Hybrid", "Native"]);
    }
}
