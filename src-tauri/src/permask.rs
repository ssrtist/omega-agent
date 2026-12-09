//! ACP `session/request_permission` broker, timeout watcher, saved prefix rules & audit log (`03 §5.5`, `PRM-04..09`).

use crate::shellperm;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ATTEND_FRESH_MS: u64 = 45_000;
const RECENT_CAP: usize = 50;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn sanitize_sid(sid: &str) -> String {
    let clean: String = sid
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
pub struct PermAuditRecord {
    pub at: u64,
    pub opened_at: u64,
    pub id: String,
    pub request_id: String,
    pub tool_call_id: String,
    pub command: String,
    pub cwd: String,
    pub choice: String, // once | session | deny | timeout | exit | cancel
    pub by: String,     // user | timeout | exit | cancel
    pub waited_ms: u64,
    pub prefix: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenPermCard {
    pub id: String,
    pub request_id: String,
    pub tool_call_id: String,
    pub command: String,
    pub cwd: String,
    pub at: u64,
    pub unattended: bool,
    pub attended: bool,
    pub timeout_sec: u64,
    pub options: Vec<String>,
    pub tool_kind: String,
    pub title: String,
    pub suggest: Option<String>,
    pub why: String,
}

pub type ReplyFn = Box<dyn FnOnce(Value) + Send + 'static>;
pub type EmitFn = Arc<dyn Fn(Value) + Send + Sync + 'static>;

struct OpenRequest {
    sid: String,
    request_id: String,
    tool_call_id: String,
    command: String,
    cwd: String,
    tool_kind: String,
    title: String,
    suggest: Option<String>,
    why: String,
    options_raw: Vec<Value>,
    opened_ms: u64,
    last_seen_ms: u64,
    unattended: bool,
    timeout_sec: u64,
    reply: Option<ReplyFn>,
}

struct BrokerInner {
    open: HashMap<String, OpenRequest>,
    attended_tabs: HashMap<String, u64>,
    recent: VecDeque<PermAuditRecord>,
    rules: Vec<String>,
    timeout_min: u64,
    stopped: bool,
}

#[derive(Clone)]
pub struct PermBroker {
    sh_home: PathBuf,
    emit: EmitFn,
    inner: Arc<Mutex<BrokerInner>>,
}

impl PermBroker {
    pub fn new(sh_home: PathBuf, initial_rules: Vec<String>, timeout_min: u64, emit: EmitFn) -> Self {
        let mut valid_rules = Vec::new();
        let mut dropped = Vec::new();
        for r in initial_rules {
            match shellperm::parse_prefix(&r) {
                Ok(c) => {
                    if !valid_rules.iter().any(|x: &String| x.eq_ignore_ascii_case(&c)) {
                        valid_rules.push(c);
                    }
                }
                Err(why) => dropped.push((r, why)),
            }
        }
        if !dropped.is_empty() {
            let log_path = sh_home.join("turns").join("harness-notes.log");
            let _ = fs::create_dir_all(sh_home.join("turns"));
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_path) {
                for (r, why) in dropped {
                    let _ = writeln!(f, "permissionRules: dropped {r:?} from config.json: {why}");
                }
            }
        }

        let broker = Self {
            sh_home,
            emit,
            inner: Arc::new(Mutex::new(BrokerInner {
                open: HashMap::new(),
                attended_tabs: HashMap::new(),
                recent: VecDeque::new(),
                rules: valid_rules,
                timeout_min: timeout_min.clamp(1, 60),
                stopped: false,
            })),
        };
        broker.start_tick_loop();
        broker
    }

    pub fn stop(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.stopped = true;
        }
    }

    pub fn set_timeout_min(&self, minutes: u64) {
        if let Ok(mut g) = self.inner.lock() {
            g.timeout_min = minutes.clamp(1, 60);
        }
    }

    pub fn saved_rules(&self) -> Vec<String> {
        self.inner
            .lock()
            .map(|g| g.rules.clone())
            .unwrap_or_default()
    }

    pub fn recent_timeouts(&self) -> Vec<PermAuditRecord> {
        self.inner
            .lock()
            .map(|g| g.recent.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn attend(&self, ids: &[String]) {
        let now = now_ms();
        if let Ok(mut g) = self.inner.lock() {
            for id in ids {
                g.attended_tabs.insert(id.clone(), now);
            }
            for req in g.open.values_mut() {
                if !req.unattended && ids.iter().any(|i| i == &req.sid) {
                    req.last_seen_ms = now;
                }
            }
        }
    }

    pub fn list_open(&self) -> Vec<OpenPermCard> {
        let now = now_ms();
        let Ok(g) = self.inner.lock() else {
            return Vec::new();
        };
        g.open
            .values()
            .map(|r| self.to_card(r, &g.attended_tabs, now))
            .collect()
    }

    fn to_card(&self, r: &OpenRequest, attended_tabs: &HashMap<String, u64>, now: u64) -> OpenPermCard {
        let attended = !r.unattended
            && attended_tabs
                .get(&r.sid)
                .map(|t| now.saturating_sub(*t) <= ATTEND_FRESH_MS)
                .unwrap_or(false);
        let options = r
            .options_raw
            .iter()
            .filter_map(|o| o.get("kind").and_then(|v| v.as_str()).map(String::from))
            .collect();
        OpenPermCard {
            id: r.sid.clone(),
            request_id: r.request_id.clone(),
            tool_call_id: r.tool_call_id.clone(),
            command: r.command.clone(),
            cwd: r.cwd.clone(),
            at: r.opened_ms,
            unattended: r.unattended,
            attended,
            timeout_sec: r.timeout_sec,
            options,
            tool_kind: r.tool_kind.clone(),
            title: r.title.clone(),
            suggest: r.suggest.clone(),
            why: r.why.clone(),
        }
    }

    /// Open a pending permission card for an incoming `session/request_permission`.
    #[allow(clippy::too_many_arguments)]
    pub fn open_request(
        &self,
        sid: String,
        request_id: String,
        tool_call: &Value,
        options_raw: Vec<Value>,
        cwd: String,
        unattended: bool,
        suggest: Option<String>,
        why: String,
        reply: ReplyFn,
    ) {
        let now = now_ms();
        let uid = format!("{sid}|{request_id}");
        let cmds = shellperm::extract_commands(tool_call);
        let command = if !cmds.is_empty() {
            cmds.join(" ; ")
        } else {
            tool_call
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("tool call")
                .to_string()
        };
        let tool_call_id = tool_call
            .get("toolCallId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let tool_kind = tool_call
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("execute")
            .to_string();
        let title = tool_call
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| {
                if tool_kind == "execute" {
                    "Antigravity wants to run a command"
                } else {
                    "Antigravity asks to use a tool"
                }
            })
            .to_string();

        let card = {
            let Ok(mut g) = self.inner.lock() else {
                return;
            };
            let timeout_sec = g.timeout_min * 60;
            let last_seen_ms = g.attended_tabs.get(&sid).copied().unwrap_or(0);
            let req = OpenRequest {
                sid: sid.clone(),
                request_id: request_id.clone(),
                tool_call_id,
                command,
                cwd,
                tool_kind,
                title,
                suggest,
                why,
                options_raw,
                opened_ms: now,
                last_seen_ms,
                unattended,
                timeout_sec,
                reply: Some(reply),
            };
            let card = self.to_card(&req, &g.attended_tabs, now);
            g.open.insert(uid, req);
            card
        };

        (self.emit)(json!({
            "kind": "permission",
            "id": card.id,
            "requestId": card.request_id,
            "toolCallId": card.tool_call_id,
            "command": card.command,
            "cwd": card.cwd,
            "at": card.at,
            "unattended": card.unattended,
            "attended": card.attended,
            "timeoutSec": card.timeout_sec,
            "options": card.options,
            "toolKind": card.tool_kind,
            "title": card.title,
            "suggest": card.suggest,
            "why": card.why
        }));
    }

    /// Answer an open permission card (`03 §5.5`).
    pub fn answer(
        &self,
        sid: &str,
        request_id: &str,
        choice: &str,
        always_prefix: Option<&str>,
        deny_rules: &[shellperm::ShellRule],
    ) -> Result<PermAuditRecord, String> {
        let uid = format!("{sid}|{request_id}");

        let validated_prefix = if choice != "deny" {
            if let Some(p) = always_prefix.map(str::trim).filter(|s| !s.is_empty()) {
                Some(shellperm::check_prefix(p, deny_rules)?)
            } else {
                None
            }
        } else {
            None
        };

        let (req, opt_id, note) = {
            let mut g = self.inner.lock().map_err(|_| "lock poisoned")?;
            let existing = g
                .open
                .get(&uid)
                .ok_or_else(|| "Permission request is no longer open.".to_string())?;
            let preferred_kind = match choice {
                "once" => "allow_once",
                "session" => "allow_always",
                "deny" => "reject_once",
                _ => return Err(format!("Unknown permission choice '{choice}'.")),
            };
            let opt_id = shellperm::find_option_id(&existing.options_raw, preferred_kind)
                .ok_or_else(|| {
                    format!("Permission request cannot be answered with '{choice}'.")
                })?;
            let req = g.open.remove(&uid).unwrap();
            let note = match choice {
                "once" => format!("✓ Allowed once: {}", req.command),
                "session" => format!("✓ Allowed for this session: {}", req.command),
                _ => format!("✕ Denied: {}", req.command),
            };
            (req, opt_id, note)
        };

        // Send JSON-RPC reply to ACP host
        let wire = json!({
            "outcome": {
                "outcome": "selected",
                "optionId": opt_id
            }
        });
        if let Some(reply_fn) = req.reply {
            reply_fn(wire);
        }

        // Persist alwaysPrefix rule if requested
        if let Some(ref prefix) = validated_prefix {
            self.add_saved_rule(prefix)?;
        }

        let now = now_ms();
        let rec = PermAuditRecord {
            at: now,
            opened_at: req.opened_ms,
            id: req.sid.clone(),
            request_id: req.request_id.clone(),
            tool_call_id: req.tool_call_id.clone(),
            command: req.command.clone(),
            cwd: req.cwd.clone(),
            choice: choice.to_string(),
            by: "user".to_string(),
            waited_ms: now.saturating_sub(req.opened_ms),
            prefix: validated_prefix,
            note,
        };
        self.write_audit(&rec);
        (self.emit)(json!({
            "kind": "permission-gone",
            "id": rec.id,
            "requestId": rec.request_id,
            "record": rec
        }));
        Ok(rec)
    }

    pub fn cancel_for_session(&self, sid: &str) {
        let removed: Vec<OpenRequest> = {
            let Ok(mut g) = self.inner.lock() else {
                return;
            };
            let keys: Vec<String> = g
                .open
                .iter()
                .filter(|(_, r)| r.sid == sid)
                .map(|(k, _)| k.clone())
                .collect();
            keys.into_iter().filter_map(|k| g.open.remove(&k)).collect()
        };
        for req in removed {
            if let Some(reply_fn) = req.reply {
                reply_fn(json!({ "outcome": { "outcome": "cancelled" } }));
            }
            let now = now_ms();
            let rec = PermAuditRecord {
                at: now,
                opened_at: req.opened_ms,
                id: req.sid.clone(),
                request_id: req.request_id.clone(),
                tool_call_id: req.tool_call_id.clone(),
                command: req.command.clone(),
                cwd: req.cwd.clone(),
                choice: "cancel".to_string(),
                by: "cancel".to_string(),
                waited_ms: now.saturating_sub(req.opened_ms),
                prefix: None,
                note: format!("✕ Not answered, the turn was stopped: {}", req.command),
            };
            self.write_audit(&rec);
            (self.emit)(json!({
                "kind": "permission-gone",
                "id": rec.id,
                "requestId": rec.request_id,
                "record": rec
            }));
        }
    }

    pub fn on_host_exit(&self, sid: &str) {
        let removed: Vec<OpenRequest> = {
            let Ok(mut g) = self.inner.lock() else {
                return;
            };
            let keys: Vec<String> = g
                .open
                .iter()
                .filter(|(_, r)| r.sid == sid)
                .map(|(k, _)| k.clone())
                .collect();
            keys.into_iter().filter_map(|k| g.open.remove(&k)).collect()
        };
        for req in removed {
            let now = now_ms();
            let rec = PermAuditRecord {
                at: now,
                opened_at: req.opened_ms,
                id: req.sid.clone(),
                request_id: req.request_id.clone(),
                tool_call_id: req.tool_call_id.clone(),
                command: req.command.clone(),
                cwd: req.cwd.clone(),
                choice: "exit".to_string(),
                by: "exit".to_string(),
                waited_ms: now.saturating_sub(req.opened_ms),
                prefix: None,
                note: format!(
                    "✕ Not answered, the Antigravity process ended: {}",
                    req.command
                ),
            };
            self.push_recent(rec.clone());
            self.write_audit(&rec);
            (self.emit)(json!({
                "kind": "permission-gone",
                "id": rec.id,
                "requestId": rec.request_id,
                "record": rec
            }));
        }
    }

    pub fn remove_saved_rule(&self, prefix: &str) -> Result<Vec<String>, String> {
        let rules = {
            let mut g = self.inner.lock().map_err(|_| "lock poisoned")?;
            g.rules.retain(|r| !r.eq_ignore_ascii_case(prefix));
            g.rules.clone()
        };
        self.persist_rules(&rules)?;
        (self.emit)(json!({ "kind": "permission-rules", "rules": rules }));
        Ok(rules)
    }

    fn add_saved_rule(&self, prefix: &str) -> Result<(), String> {
        let rules = {
            let mut g = self.inner.lock().map_err(|_| "lock poisoned")?;
            if !g.rules.iter().any(|r| r.eq_ignore_ascii_case(prefix)) {
                g.rules.push(prefix.to_string());
            }
            g.rules.clone()
        };
        self.persist_rules(&rules)?;
        (self.emit)(json!({ "kind": "permission-rules", "rules": rules }));
        Ok(())
    }

    fn persist_rules(&self, rules: &[String]) -> Result<(), String> {
        let cfg_path = self.sh_home.join("config.json");
        let tmp_path = self.sh_home.join("config.perm.tmp");
        let mut doc = if cfg_path.exists() {
            let raw = fs::read_to_string(&cfg_path).map_err(|e| e.to_string())?;
            serde_json::from_str::<Value>(&raw).unwrap_or_else(|_| json!({}))
        } else {
            json!({})
        };
        if let Some(obj) = doc.as_object_mut() {
            obj.insert("permissionRules".to_string(), json!(rules));
        }
        let bytes = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
        fs::create_dir_all(&self.sh_home).map_err(|e| e.to_string())?;
        fs::write(&tmp_path, bytes).map_err(|e| e.to_string())?;
        fs::rename(&tmp_path, &cfg_path).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn push_recent(&self, rec: PermAuditRecord) {
        if let Ok(mut g) = self.inner.lock() {
            g.recent.push_front(rec);
            while g.recent.len() > RECENT_CAP {
                g.recent.pop_back();
            }
        }
    }

    fn write_audit(&self, rec: &PermAuditRecord) {
        let dir = self.sh_home.join("permissions");
        let _ = fs::create_dir_all(&dir);
        let path = dir.join(format!("{}.jsonl", sanitize_sid(&rec.id)));
        if let Ok(line) = serde_json::to_string(rec) {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
                let _ = writeln!(f, "{line}");
            }
        }
    }

    fn start_tick_loop(&self) {
        let this = self.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let now = now_ms();
            let expired: Vec<OpenRequest> = {
                let Ok(mut g) = this.inner.lock() else {
                    break;
                };
                if g.stopped {
                    break;
                }
                let mut due = Vec::new();
                for (uid, req) in &g.open {
                    let attended = !req.unattended
                        && g.attended_tabs
                            .get(&req.sid)
                            .map(|t| now.saturating_sub(*t) <= ATTEND_FRESH_MS)
                            .unwrap_or(false);
                    if attended {
                        continue;
                    }
                    let base = req.opened_ms.max(req.last_seen_ms);
                    if now.saturating_sub(base) >= req.timeout_sec * 1000 {
                        due.push(uid.clone());
                    }
                }
                due.into_iter().filter_map(|k| g.open.remove(&k)).collect()
            };

            for req in expired {
                let wire = match shellperm::find_option_id(&req.options_raw, "reject_once") {
                    Some(opt) => json!({ "outcome": { "outcome": "selected", "optionId": opt } }),
                    None => json!({ "outcome": { "outcome": "cancelled" } }),
                };
                if let Some(reply_fn) = req.reply {
                    reply_fn(wire);
                }
                let mins = (req.timeout_sec / 60).max(1);
                let rec = PermAuditRecord {
                    at: now,
                    opened_at: req.opened_ms,
                    id: req.sid.clone(),
                    request_id: req.request_id.clone(),
                    tool_call_id: req.tool_call_id.clone(),
                    command: req.command.clone(),
                    cwd: req.cwd.clone(),
                    choice: "timeout".to_string(),
                    by: "timeout".to_string(),
                    waited_ms: now.saturating_sub(req.opened_ms),
                    prefix: None,
                    note: format!("✕ Denied after {mins} min, nobody answered: {}", req.command),
                };
                this.push_recent(rec.clone());
                this.write_audit(&rec);
                (this.emit)(json!({
                    "kind": "permission-gone",
                    "id": rec.id,
                    "requestId": rec.request_id,
                    "record": rec
                }));
            }
        });
    }

    pub fn audit_path(sh_home: &Path, sid: &str) -> PathBuf {
        sh_home
            .join("permissions")
            .join(format!("{}.jsonl", sanitize_sid(sid)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn prm_04_08_answer_saves_prefix_and_writes_audit_jsonl() {
        let root = std::env::temp_dir().join(format!("sh-permask-{}", now_ms()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let events: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let ev_c = events.clone();
        let broker = PermBroker::new(
            root.clone(),
            vec!["python".to_string(), "cargo test".to_string()],
            2,
            Arc::new(move |v| {
                ev_c.lock().unwrap().push(v);
            }),
        );
        // `python` should have been dropped at load, keeping only `cargo test`
        assert_eq!(broker.saved_rules(), vec!["cargo test".to_string()]);

        let replied = Arc::new(AtomicBool::new(false));
        let rep_c = replied.clone();
        broker.open_request(
            "sess-1".into(),
            "42".into(),
            &json!({"toolCallId": "tc-1", "kind": "execute", "rawInput": {"command": "cargo clippy"}}),
            vec![
                json!({"optionId": "allow-1", "kind": "allow_once"}),
                json!({"optionId": "deny-1", "kind": "reject_once"}),
            ],
            "C:\\work".into(),
            false,
            Some("cargo clippy".into()),
            "Not in your always-allowed commands.".into(),
            Box::new(move |val| {
                assert_eq!(val["outcome"]["optionId"], "allow-1");
                rep_c.store(true, Ordering::SeqCst);
            }),
        );

        let rec = broker
            .answer("sess-1", "42", "once", Some("cargo clippy"), &[])
            .unwrap();
        assert!(replied.load(Ordering::SeqCst));
        assert_eq!(rec.choice, "once");
        assert!(broker.saved_rules().contains(&"cargo clippy".to_string()));
        let audit_file = PermBroker::audit_path(&root, "sess-1");
        assert!(audit_file.is_file());
        let raw = fs::read_to_string(&audit_file).unwrap();
        assert!(raw.contains("cargo clippy"));

        broker.stop();
        let _ = fs::remove_dir_all(&root);
    }
}
