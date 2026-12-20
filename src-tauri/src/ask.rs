//! File-based `omega-ask` watcher, cooperative inbox, and detached relay monitor (`03 §6`, `ASK-*`, `INB-*`, `RLY-*`).

use crate::sessions;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn is_valid_rid(rid: &str) -> bool {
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskRequest {
    pub rid: String,
    pub sid: String,
    pub question: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub choices: Vec<String>,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub pid: u32,
    #[serde(default)]
    pub created: u64,
    #[serde(default = "default_timeout_s")]
    pub timeout: u64,
    #[serde(default)]
    pub recommend: Option<usize>,
    #[serde(default)]
    pub parked_until: Option<u64>,
    #[serde(default)]
    pub slices: u32,
}

fn default_timeout_s() -> u64 {
    1800
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxMessage {
    pub id: String,
    pub text: String,
    pub created: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InboxFile {
    #[serde(default)]
    pub messages: Vec<InboxMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayRecord {
    pub relay: String,
    pub sid: String,
    #[serde(default)]
    pub status_file: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub created: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayView {
    pub relay: String,
    pub sid: String,
    pub name: String,
    pub state: String, // running | stalled | finished | exited
    pub error: Option<String>,
    pub started_at: u64,
    pub last_event_at: u64,
    pub registered_at: u64,
    pub status_file: String,
    pub status_line: Option<String>,
    pub notify: bool,
}

pub type EmitFn = Arc<dyn Fn(Value) + Send + Sync + 'static>;

fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return true;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return false;
            }
            let mut code: u32 = 0;
            let ok = GetExitCodeProcess(h, &mut code);
            CloseHandle(h);
            ok != 0 && code == STILL_ACTIVE as u32
        }
    }
    #[cfg(unix)]
    {
        let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
        rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(all(not(windows), not(unix)))]
    {
        true
    }
}

/// Acquire a create-new lock file with 5 s stale threshold and 3 s give-up (`03 §6.2`).
pub fn with_file_lock<T, F: FnOnce() -> Result<T, String>>(
    lock_path: &Path,
    f: F,
) -> Result<T, String> {
    let deadline = now_ms() + 3_000;
    loop {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(lock_path)
        {
            Ok(mut lf) => {
                let _ = write!(lf, "{}", std::process::id());
                let res = f();
                let _ = fs::remove_file(lock_path);
                return res;
            }
            Err(_) => {
                // Remove stale lock older than 5 s
                if let Ok(meta) = fs::metadata(lock_path) {
                    if let Ok(modified) = meta.modified() {
                        if modified.elapsed().unwrap_or_default() > Duration::from_secs(5) {
                            let _ = fs::remove_file(lock_path);
                            continue;
                        }
                    }
                }
                if now_ms() >= deadline {
                    return Err(format!(
                        "Timed out acquiring lock {}",
                        lock_path.display()
                    ));
                }
                std::thread::sleep(Duration::from_millis(35));
            }
        }
    }
}

#[derive(Clone)]
pub struct AskManager {
    ask_dir: PathBuf,
    sh_home: PathBuf,
    emit: EmitFn,
    known: Arc<Mutex<HashMap<String, AskRequest>>>,
    relay_notified: Arc<Mutex<HashMap<String, String>>>,
    stopped: Arc<Mutex<bool>>,
}

impl AskManager {
    pub fn new(ask_dir: PathBuf, sh_home: PathBuf, emit: EmitFn) -> Self {
        let _ = fs::create_dir_all(&ask_dir);
        let mgr = Self {
            ask_dir,
            sh_home,
            emit,
            known: Arc::new(Mutex::new(HashMap::new())),
            relay_notified: Arc::new(Mutex::new(HashMap::new())),
            stopped: Arc::new(Mutex::new(false)),
        };
        mgr.start_watch_loop();
        mgr
    }

    pub fn ask_dir(&self) -> &Path {
        &self.ask_dir
    }

    pub fn stop(&self) {
        if let Ok(mut s) = self.stopped.lock() {
            *s = true;
        }
    }

    /// Map `acp-<nonce>` -> real session id (`03 §6.2`).
    pub fn write_acp_sid_map(&self, nonce_id: &str, real_sid: &str) {
        let path = self.ask_dir.join(format!("{nonce_id}.sid"));
        let _ = fs::create_dir_all(&self.ask_dir);
        let _ = fs::write(&path, real_sid);
    }

    pub fn remove_acp_sid_map(&self, nonce_id: &str) {
        let _ = fs::remove_file(self.ask_dir.join(format!("{nonce_id}.sid")));
    }

    fn resolve_sid(&self, sid: &str) -> String {
        if sid.starts_with("acp-") {
            let map = self.ask_dir.join(format!("{sid}.sid"));
            if let Ok(real) = fs::read_to_string(&map) {
                let t = real.trim();
                if !t.is_empty() {
                    return t.to_string();
                }
            }
        }
        sid.to_string()
    }

    /// Scan `ask_dir` once, removing dead-PID unparked requests and returning active asks.
    pub fn scan_once(&self) -> Vec<AskRequest> {
        let now = now_ms();
        let mut active = Vec::new();
        let Ok(rd) = fs::read_dir(&self.ask_dir) else {
            return active;
        };

        for entry in rd.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.ends_with(".req.json") {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(mut req) = serde_json::from_str::<AskRequest>(&raw) else {
                continue;
            };
            if !is_valid_rid(&req.rid) {
                continue;
            }
            req.sid = self.resolve_sid(&req.sid);

            // Already answered? Wait for helper to clean up, don't show card.
            let ans_path = self.ask_dir.join(format!("{}.ans.json", req.rid));
            if ans_path.exists() {
                continue;
            }

            // Dead PID cleanup (unless parked and parkedUntil not yet passed)
            let parked_ok = req
                .parked_until
                .map(|until| now < until)
                .unwrap_or(false);
            if !parked_ok && req.pid > 0 && !pid_alive(req.pid) {
                let _ = fs::remove_file(&path);
                continue;
            }

            active.push(req);
        }

        active.sort_by_key(|r| r.created);
        active
    }

    fn start_watch_loop(&self) {
        let this = self.clone();
        std::thread::spawn(move || loop {
            if this.stopped.lock().map(|s| *s).unwrap_or(true) {
                break;
            }
            let current = this.scan_once();
            let current_map: HashMap<String, AskRequest> = current
                .into_iter()
                .map(|r| (r.rid.clone(), r))
                .collect();

            let mut to_emit_new = Vec::new();
            let mut to_emit_gone = Vec::new();

            if let Ok(mut known) = this.known.lock() {
                for (rid, req) in &current_map {
                    if !known.contains_key(rid) {
                        to_emit_new.push(req.clone());
                    }
                }
                let gone_rids: Vec<String> = known
                    .keys()
                    .filter(|rid| !current_map.contains_key(*rid))
                    .cloned()
                    .collect();
                for rid in gone_rids {
                    if let Some(old) = known.remove(&rid) {
                        to_emit_gone.push((old.sid, rid));
                    }
                }
                for req in &to_emit_new {
                    known.insert(req.rid.clone(), req.clone());
                }
            }

            for req in to_emit_new {
                (this.emit)(json!({
                    "kind": "ask",
                    "id": req.sid,
                    "ask": req
                }));
            }
            for (sid, rid) in to_emit_gone {
                (this.emit)(json!({
                    "kind": "ask-gone",
                    "id": sid,
                    "rid": rid
                }));
            }

            std::thread::sleep(Duration::from_millis(300));
        });
    }

    pub fn list_asks(&self, sid_filter: Option<&str>) -> Vec<AskRequest> {
        let all = self.scan_once();
        match sid_filter {
            Some(sid) if !sid.is_empty() => all.into_iter().filter(|a| a.sid == sid).collect(),
            _ => all,
        }
    }

    pub fn answer_ask(&self, rid: &str, answer: &str) -> Result<(), String> {
        if !is_valid_rid(rid) {
            return Err(format!("Invalid question id '{rid}'."));
        }
        let ans_path = self.ask_dir.join(format!("{rid}.ans.json"));
        let tmp_path = self.ask_dir.join(format!("{rid}.ans.tmp"));
        let payload = json!({
            "answer": answer,
            "at": now_ms()
        });
        let text = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        fs::write(&tmp_path, text)
            .map_err(|e| e.to_string())?;
        fs::rename(&tmp_path, &ans_path).map_err(|e| e.to_string())?;

        if let Ok(mut known) = self.known.lock() {
            if let Some(old) = known.remove(rid) {
                (self.emit)(json!({ "kind": "ask-gone", "id": old.sid, "rid": rid }));
            }
        }
        Ok(())
    }

    pub fn skip_ask(&self, rid: &str, reason: &str) -> Result<(), String> {
        if !is_valid_rid(rid) {
            return Err(format!("Invalid question id '{rid}'."));
        }
        let ans_path = self.ask_dir.join(format!("{rid}.ans.json"));
        let tmp_path = self.ask_dir.join(format!("{rid}.ans.tmp"));
        let payload = json!({
            "answer": "",
            "skip": true,
            "reason": if reason.trim().is_empty() { "skipped by the user" } else { reason.trim() },
            "at": now_ms()
        });
        let text = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        fs::write(&tmp_path, text)
            .map_err(|e| e.to_string())?;
        fs::rename(&tmp_path, &ans_path).map_err(|e| e.to_string())?;

        if let Ok(mut known) = self.known.lock() {
            if let Some(old) = known.remove(rid) {
                (self.emit)(json!({ "kind": "ask-gone", "id": old.sid, "rid": rid }));
            }
        }
        Ok(())
    }

    /// Withdraw all open questions for a session when its turn finishes or stops (`ASK-11`).
    pub fn finish_turn(&self, sid: &str, reason: &str) {
        for req in self.list_asks(Some(sid)) {
            let _ = self.skip_ask(&req.rid, reason);
            let _ = fs::remove_file(self.ask_dir.join(format!("{}.req.json", req.rid)));
        }
    }

    /// Skip all pending asks across all sessions (e.g., on close with "Let them finish").
    pub fn skip_all(&self, reason: &str) {
        for req in self.scan_once() {
            let _ = self.skip_ask(&req.rid, reason);
        }
    }

    // -------------------------------------------------------------------------
    // Cooperative inbox (`03 §6.6`, `INB-01..02`)
    // -------------------------------------------------------------------------

    fn inbox_paths(&self, sid: &str) -> (PathBuf, PathBuf) {
        let s = sanitize_id(sid);
        (
            self.ask_dir.join(format!("{s}.inbox.json")),
            self.ask_dir.join(format!("{s}.inbox.lock")),
        )
    }

    pub fn inbox_post(
        &self,
        sid: &str,
        mid: &str,
        text: &str,
        update: bool,
    ) -> Result<Vec<InboxMessage>, String> {
        let (path, lock) = self.inbox_paths(sid);
        with_file_lock(&lock, || {
            let mut file: InboxFile = fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            if update {
                if let Some(existing) = file.messages.iter_mut().find(|m| m.id == mid) {
                    existing.text = text.to_string();
                    existing.created = now_ms();
                } else {
                    file.messages.push(InboxMessage {
                        id: mid.to_string(),
                        text: text.to_string(),
                        created: now_ms(),
                    });
                }
            } else {
                file.messages.push(InboxMessage {
                    id: mid.to_string(),
                    text: text.to_string(),
                    created: now_ms(),
                });
            }
            let tmp = path.with_extension("json.tmp");
            let text = serde_json::to_string(&file).map_err(|e| e.to_string())?;
            fs::write(&tmp, text).map_err(|e| e.to_string())?;
            fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
            Ok(file.messages)
        })
    }

    pub fn inbox_list(&self, sid: &str) -> Vec<InboxMessage> {
        let (path, _) = self.inbox_paths(sid);
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<InboxFile>(&s).ok())
            .map(|f| f.messages)
            .unwrap_or_default()
    }

    /// Withdraw a pending message; returns `true` if it was still present, `false` if already taken.
    pub fn inbox_withdraw(&self, sid: &str, mid: &str) -> Result<bool, String> {
        let (path, lock) = self.inbox_paths(sid);
        with_file_lock(&lock, || {
            let mut file: InboxFile = fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            let before = file.messages.len();
            file.messages.retain(|m| m.id != mid);
            let removed = file.messages.len() < before;
            if removed {
                let tmp = path.with_extension("json.tmp");
                let text = serde_json::to_string(&file).map_err(|e| e.to_string())?;
                fs::write(&tmp, text)
                    .map_err(|e| e.to_string())?;
                fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
            }
            Ok(removed)
        })
    }

    // -------------------------------------------------------------------------
    // Detached relays (`03 §6.7`, `RLY-01..05`)
    // -------------------------------------------------------------------------

    pub fn relays_list(&self, sid_filter: Option<&str>) -> Vec<RelayView> {
        let mut out = Vec::new();
        let Ok(rd) = fs::read_dir(&self.ask_dir) else {
            return out;
        };
        let now = now_ms();

        for entry in rd.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.ends_with(".relay.json") {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(rec) = serde_json::from_str::<RelayRecord>(&raw) else {
                continue;
            };
            let parent_sid = self.resolve_sid(&rec.sid);
            if let Some(filter) = sid_filter {
                if !filter.is_empty() && parent_sid != filter {
                    continue;
                }
            }

            let (state, error, started_at, last_event_at) =
                compute_relay_state(&rec.relay, rec.created, now);
            let status_line = read_last_nonempty_line(&rec.status_file);

            let notify = if matches!(state.as_str(), "finished" | "exited" | "stalled") {
                if let Ok(mut map) = self.relay_notified.lock() {
                    let prev = map.get(&rec.relay).cloned();
                    if prev.as_deref() != Some(state.as_str()) {
                        map.insert(rec.relay.clone(), state.clone());
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };

            out.push(RelayView {
                relay: rec.relay.clone(),
                sid: parent_sid,
                name: if rec.name.is_empty() {
                    rec.relay.chars().take(12).collect()
                } else {
                    rec.name
                },
                state,
                error,
                started_at,
                last_event_at,
                registered_at: rec.created,
                status_file: rec.status_file,
                status_line,
                notify,
            });
        }
        out.sort_by_key(|r| r.registered_at);
        out
    }

    pub fn relay_dismiss(&self, relay_id: &str) -> Result<(), String> {
        let p = self.ask_dir.join(format!("{}.relay.json", sanitize_id(relay_id)));
        if p.exists() {
            fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn relay_lineage(&self) -> Value {
        let path = self.sh_home.join("relay-lineage.json");
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!({ "relays": {} }))
    }

    /// Resume a detached relay using `agy -p continue --resume <id>` with clean env (`RLY-03`).
    pub fn relay_resume(&self, agy_path: &str, relay_id: &str, cwd: &Path) -> Result<Value, String> {
        let turns_dir = self.sh_home.join("turns");
        let _ = fs::create_dir_all(&turns_dir);
        let log_path = turns_dir.join(format!(
            "relay-{}-{}.out.log",
            sanitize_id(relay_id),
            now_ms()
        ));
        let log_file = fs::File::create(&log_path).map_err(|e| e.to_string())?;
        let log_err = log_file.try_clone().map_err(|e| e.to_string())?;

        let mut cmd = std::process::Command::new(agy_path);
        cmd.args([
            "-p",
            "continue",
            "--resume",
            relay_id,
            "--output-format",
            "stream-json",
            "--print-timeout",
            "0s",
        ])
        .current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(log_file))
        .stderr(std::process::Stdio::from(log_err));

        // Strip SH_* variables so the detached relay runs independently
        let strip_keys: HashSet<String> = std::env::vars()
            .map(|(k, _)| k)
            .filter(|k| {
                k.starts_with("SH_")
                    || k == "COPILOT_AGENT_SESSION_ID"
                    || k == "COPILOT_CUSTOM_INSTRUCTIONS_DIRS"
            })
            .collect();
        for k in strip_keys {
            cmd.env_remove(k);
        }

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB);

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed to resume relay {relay_id}: {e}"))?;
        Ok(json!({
            "resumed": true,
            "pid": child.id(),
            "log": log_path.to_string_lossy().to_string()
        }))
    }
}

fn read_last_nonempty_line(path: &str) -> Option<String> {
    if path.trim().is_empty() {
        return None;
    }
    let raw = fs::read_to_string(path).ok()?;
    raw.lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|s| s.chars().take(240).collect())
}

/// Relay state machine (`03 §6.7`, `RLY-02`): reads the relay's brain transcript & mtime.
pub fn compute_relay_state(
    relay_id: &str,
    registered_ms: u64,
    now: u64,
) -> (String, Option<String>, u64, u64) {
    let ev_val = sessions::read_events(relay_id, None, None, Some(256 * 1024));
    let events: Vec<Value> = ev_val
        .get("events")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let last_mtime = sessions::transcript_mtime_ms(relay_id).unwrap_or(0);
    if events.is_empty() {
        if now.saturating_sub(registered_ms) <= 120_000 {
            return ("running".into(), None, registered_ms, registered_ms);
        }
        return (
            "exited".into(),
            Some("No session output within 2 minutes of registration.".into()),
            registered_ms,
            0,
        );
    }

    let mut last_user_idx: Option<usize> = None;
    let mut last_asst_idx: Option<usize> = None;
    let mut last_err: Option<(usize, String)> = None;

    for (i, item) in events.iter().enumerate() {
        match item.get("type").and_then(|v| v.as_str()).unwrap_or("") {
            "user.message" => last_user_idx = Some(i),
            "assistant.message" => last_asst_idx = Some(i),
            "session.error" => {
                let msg = item
                    .pointer("/data/message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Relay error")
                    .to_string();
                last_err = Some((i, msg));
            }
            _ => {}
        }
    }

    let last_event_at = if last_mtime > 0 { last_mtime } else { registered_ms };
    let idle_ms = now.saturating_sub(last_event_at);

    if let Some((err_i, msg)) = last_err {
        if last_asst_idx.map(|a| err_i > a).unwrap_or(true) {
            return ("exited".into(), Some(msg), registered_ms, last_event_at);
        }
    }

    if let (Some(u), Some(a)) = (last_user_idx, last_asst_idx) {
        if a > u && idle_ms > 15_000 {
            return ("finished".into(), None, registered_ms, last_event_at);
        }
    }

    if idle_ms > 600_000 {
        return (
            "stalled".into(),
            Some("No activity for more than 10 minutes.".into()),
            registered_ms,
            last_event_at,
        );
    }

    ("running".into(), None, registered_ms, last_event_at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ask_02_inb_01_inbox_post_list_withdraw_and_ask_answer() {
        let root = std::env::temp_dir().join(format!("sh-ask-test-{}", now_ms()));
        let _ = fs::remove_dir_all(&root);
        let ask_dir = root.join("asks");
        let sh_home = root.join("home");
        fs::create_dir_all(&ask_dir).unwrap();
        fs::create_dir_all(&sh_home).unwrap();

        let mgr = AskManager::new(ask_dir.clone(), sh_home, Arc::new(|_| {}));

        // Inbox post / update / list / withdraw
        mgr.inbox_post("s1", "st1", "first steer", true).unwrap();
        mgr.inbox_post("s1", "st1", "updated steer", true).unwrap();
        let msgs = mgr.inbox_list("s1");
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].text, "updated steer");
        assert!(mgr.inbox_withdraw("s1", "st1").unwrap());
        assert!(!mgr.inbox_withdraw("s1", "st1").unwrap());
        assert!(mgr.inbox_list("s1").is_empty());

        // Ask request + answer round-trip
        let req = AskRequest {
            rid: "abcdef123456".into(),
            sid: "s1".into(),
            question: "Which branch?".into(),
            description: String::new(),
            choices: vec!["main".into(), "dev".into()],
            from: String::new(),
            pid: std::process::id(),
            created: now_ms(),
            timeout: 60,
            recommend: Some(1),
            parked_until: None,
            slices: 0,
        };
        fs::write(
            ask_dir.join("abcdef123456.req.json"),
            serde_json::to_string(&req).unwrap(),
        )
        .unwrap();
        let found = mgr.list_asks(Some("s1"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].question, "Which branch?");

        mgr.answer_ask("abcdef123456", "main").unwrap();
        let ans_raw = fs::read_to_string(ask_dir.join("abcdef123456.ans.json")).unwrap();
        assert!(ans_raw.contains("\"main\""));

        mgr.stop();
        let _ = fs::remove_dir_all(&root);
    }
}
