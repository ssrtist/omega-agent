use crate::config::{
    apply_set_config, default_workspace_root, expand_tilde, load_config_at, load_global_at,
    load_workspace_at, save_global_at, save_workspace_at,
};
use crate::engine::agy::AgyBackend;
use crate::engine::{EngineBackend, EngineResolveInfo};
use crate::workspace::{
    ensure_item_folder, load_mru, now_epoch_ms, workspace_name,
};
use serde_json::{json, Value};
use std::cell::Cell;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

thread_local! {
    static CALL_BUDGET_SECS: Cell<u64> = const { Cell::new(90) };
}

pub fn current_budget_secs() -> u64 {
    CALL_BUDGET_SECS.with(|c| c.get())
}

pub fn with_budget<T>(secs: u64, f: impl FnOnce() -> T) -> T {
    struct Guard(u64);
    impl Drop for Guard {
        fn drop(&mut self) {
            CALL_BUDGET_SECS.with(|c| c.set(self.0));
        }
    }
    let prev = CALL_BUDGET_SECS.with(|c| c.replace(secs));
    let _g = Guard(prev);
    f()
}

pub type EmitFn = Arc<dyn Fn(Value) + Send + Sync>;

#[derive(Default)]
pub struct Inner {
    pub close_acked: bool,
    pub closing: bool,
    pub running_turns: usize,
    pub queued_turns: usize,
    pub acp_cap: u32,
    pub context_policy: Value,
}

pub struct Core {
    pub sh_home: PathBuf,
    pub workspace: PathBuf,
    pub config: Value,
    pub engine: Arc<dyn EngineBackend>,
    pub engine_info: EngineResolveInfo,
    pub emit: EmitFn,
    pub inner: Mutex<Inner>,
}

impl Core {
    pub fn new(sh_home: PathBuf, workspace: PathBuf, config: Value, emit: EmitFn) -> Self {
        let engine: Arc<dyn EngineBackend> = Arc::new(AgyBackend::new());
        let configured_path = config
            .get("agyPath")
            .and_then(|v| v.as_str())
            .unwrap_or("agy");
        let engine_info = engine.resolve(configured_path);

        // PRD-10: create required directories and perform startup housekeeping
        let _ = fs::create_dir_all(sh_home.join("turns"));
        let _ = fs::create_dir_all(sh_home.join("attachments"));
        let _ = fs::create_dir_all(sh_home.join("cache").join("work"));
        let _ = fs::create_dir_all(sh_home.join("logs"));
        let asks_dir = workspace.join(".simple-harness").join("asks");
        let _ = fs::create_dir_all(&asks_dir);
        let _ = fs::remove_file(asks_dir.join("closed"));

        prune_older_than(&sh_home.join("turns"), Duration::from_secs(3 * 86_400));
        prune_older_than(&sh_home.join("logs"), Duration::from_secs(14 * 86_400));
        prune_connector_temps(&sh_home.join("connectors"), Duration::from_secs(15 * 60));

        Self {
            sh_home,
            workspace,
            config,
            engine,
            engine_info,
            emit,
            inner: Mutex::new(Inner {
                acp_cap: 8,
                ..Inner::default()
            }),
        }
    }

    pub fn emit_event(&self, payload: Value) {
        (self.emit)(payload);
    }

    pub fn is_close_acked(&self) -> bool {
        self.inner.lock().map(|g| g.close_acked).unwrap_or(false)
    }

    pub fn idle_for_close(&self) -> bool {
        self.inner
            .lock()
            .map(|g| g.running_turns == 0 && g.queued_turns == 0)
            .unwrap_or(true)
    }

    pub fn shutdown(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.closing = true;
        }
    }

    /// Single generic `call(cmd, args)` IPC dispatcher (03 §3.2, §3.3).
    pub fn dispatch(&self, cmd: &str, args: Value) -> Result<Value, String> {
        let budget = match cmd {
            "doctor_run" | "update_check" | "update_install" | "skill_install" => 600,
            _ => 90,
        };
        with_budget(budget, || self.dispatch_inner(cmd, args))
    }

    fn dispatch_inner(&self, cmd: &str, args: Value) -> Result<Value, String> {
        match cmd {
            "get_config" => {
                let ws_state = load_workspace_at(&self.workspace);
                let default_cwd = ws_state
                    .get("newSessionCwd")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty() && Path::new(s).is_dir())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| self.workspace.to_string_lossy().to_string());

                let mut cfg = load_config_at(&self.sh_home);
                if let Some(obj) = cfg.as_object_mut() {
                    obj.insert("backend".into(), json!("rust"));
                    obj.insert("engineId".into(), json!(self.engine.id()));
                    obj.insert("engineName".into(), json!(self.engine.display_name()));
                    obj.insert(
                        "agyHome".into(),
                        json!(self.engine.home_dir().to_string_lossy().to_string()),
                    );
                    obj.insert(
                        "shHome".into(),
                        json!(self.sh_home.to_string_lossy().to_string()),
                    );
                    obj.insert(
                        "workspace".into(),
                        json!(self.workspace.to_string_lossy().to_string()),
                    );
                    obj.insert("workspaceName".into(), json!(workspace_name(&self.workspace)));
                    obj.insert(
                        "defaultWorkspaceRoot".into(),
                        json!(default_workspace_root().to_string_lossy().to_string()),
                    );
                    obj.insert("defaultCwd".into(), json!(default_cwd));
                    obj.insert("pid".into(), json!(std::process::id()));
                    obj.insert("version".into(), json!(env!("CARGO_PKG_VERSION")));
                    obj.insert("engine".into(), json!(self.engine_info));
                }
                Ok(cfg)
            }
            "get_global" => Ok(load_global_at(&self.sh_home)),
            "save_global" => {
                let state = args.get("state").ok_or("missing state")?;
                save_global_at(&self.sh_home, state)?;
                Ok(json!({ "saved": true }))
            }
            "get_workspace" => Ok(load_workspace_at(&self.workspace)),
            "save_workspace" => {
                let state = args.get("state").ok_or("missing state")?;
                let saved = save_workspace_at(&self.workspace, state)?;
                Ok(json!({ "saved": saved }))
            }
            "list_workspaces" => {
                let mru = load_mru(&self.sh_home);
                serde_json::to_value(&mru).map_err(|e| e.to_string())
            }
            "set_default_workspace_root" => {
                let raw = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let mut cfg = load_config_at(&self.sh_home);
                let val = if raw.is_empty() {
                    default_workspace_root().to_string_lossy().to_string()
                } else {
                    expand_tilde(raw).to_string_lossy().to_string()
                };
                if let Some(obj) = cfg.as_object_mut() {
                    obj.insert("defaultWorkspaceRoot".into(), json!(val));
                }
                crate::config::atomic_write_json(&self.sh_home.join("config.json"), &cfg)?;
                Ok(json!({ "saved": true, "defaultWorkspaceRoot": val }))
            }
            "open_workspace" => {
                let raw = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or("missing path")?;
                let target = expand_tilde(raw);
                if !target.is_absolute() {
                    return Err("path must be absolute".into());
                }
                fs::create_dir_all(&target)
                    .map_err(|e| format!("create workspace {}: {e}", target.display()))?;
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let mut cmd = Command::new(exe);
                cmd.arg(&target).current_dir(crate::config::user_home());
                cmd.spawn().map_err(|e| format!("spawn harness: {e}"))?;
                Ok(json!({ "opened": target.to_string_lossy().to_string() }))
            }
            "workspace_root" => {
                let exists = self.workspace.is_dir();
                let fallback = !exists;
                let path = if exists {
                    self.workspace.clone()
                } else {
                    crate::config::user_home()
                };
                Ok(json!({
                    "path": path.to_string_lossy().to_string(),
                    "workspace": self.workspace.to_string_lossy().to_string(),
                    "fallback": fallback
                }))
            }
            "restart_app" => {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let mut cmd = Command::new(exe);
                cmd.arg(&self.workspace)
                    .env("SH_WAIT_PID", std::process::id().to_string())
                    .current_dir(crate::config::user_home());
                cmd.spawn().map_err(|e| format!("spawn successor: {e}"))?;
                Ok(json!({ "restarting": true }))
            }
            "ensure_item_folder" => {
                let type_id = args
                    .get("typeId")
                    .and_then(|v| v.as_str())
                    .ok_or("missing typeId")?;
                let key = args
                    .get("key")
                    .and_then(|v| v.as_str())
                    .ok_or("missing key")?;
                let title = args
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or(key);
                let path = ensure_item_folder(&self.workspace, type_id, key, title)?;
                Ok(json!({ "path": path.to_string_lossy().to_string() }))
            }
            "reveal" => {
                let raw = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or("missing path")?;
                let target = expand_tilde(raw);
                if !target.exists() {
                    return Err(format!("path does not exist: {}", target.display()));
                }
                let mut c = Command::new("explorer.exe");
                if target.is_file() {
                    c.arg(format!("/select,{}", target.display()));
                } else {
                    c.arg(&target);
                }
                c.spawn().map_err(|e| format!("reveal failed: {e}"))?;
                Ok(json!({ "ok": true }))
            }
            "set_config" => {
                let values = args
                    .get("values")
                    .and_then(|v| v.as_object())
                    .ok_or("missing values object")?;
                apply_set_config(&self.sh_home, values)
            }
            "paths_exist" => {
                let arr = args
                    .get("paths")
                    .and_then(|v| v.as_array())
                    .ok_or("missing paths array")?;
                let out: Vec<Value> = arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .map(|raw| {
                        let p = expand_tilde(raw);
                        json!({
                            "path": p.to_string_lossy().to_string(),
                            "dir": p.is_dir(),
                            "file": p.is_file()
                        })
                    })
                    .collect();
                Ok(Value::Array(out))
            }
            "about_static" => {
                let exe = std::env::current_exe()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                let global = load_global_at(&self.sh_home);
                let wt_count = global
                    .get("workTypes")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                Ok(json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "exe": exe,
                    "tauri": "2",
                    "backend": "Tauri · Rust",
                    "engineId": self.engine.id(),
                    "engineName": self.engine.display_name(),
                    "engine": self.engine_info,
                    "workspace": self.workspace.to_string_lossy().to_string(),
                    "shHome": self.sh_home.to_string_lossy().to_string(),
                    "agyHome": self.engine.home_dir().to_string_lossy().to_string(),
                    "agyPathConfig": self.config.get("agyPath").and_then(|v| v.as_str()).unwrap_or("agy"),
                    "workTypeCount": wt_count
                }))
            }
            "hints_env" => {
                let suppressed = std::env::var("SH_HINTS").ok().as_deref() == Some("0");
                Ok(json!({ "suppressed": suppressed }))
            }
            "log_note" => {
                let raw = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
                let clipped: String = raw.chars().take(500).collect();
                let log_path = self.sh_home.join("turns").join("harness-notes.log");
                if let Ok(mut f) = fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&log_path)
                {
                    let _ = writeln!(f, "{} {}", now_epoch_ms(), clipped);
                }
                Ok(json!({ "logged": true }))
            }
            "close_ack" => {
                if let Ok(mut g) = self.inner.lock() {
                    g.close_acked = true;
                }
                Ok(json!({ "acked": true }))
            }
            "set_closing" => {
                let on = args.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
                let asks_closed = args
                    .get("asksClosed")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if let Ok(mut g) = self.inner.lock() {
                    g.closing = on;
                }
                if asks_closed {
                    let marker = self.workspace.join(".simple-harness").join("asks").join("closed");
                    let _ = fs::write(&marker, b"1");
                }
                Ok(json!({ "closing": on, "asksClosed": asks_closed }))
            }
            "runtime" => {
                let max_c = self
                    .config
                    .get("maxConcurrent")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(4);
                let g = self.inner.lock().map_err(|_| "lock poisoned")?;
                Ok(json!({
                    "running": g.running_turns,
                    "queues": {},
                    "maxConcurrent": max_c
                }))
            }
            "acp_config" => {
                let cap = args
                    .get("cap")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(8)
                    .clamp(1, 64) as u32;
                if let Ok(mut g) = self.inner.lock() {
                    g.acp_cap = cap;
                }
                Ok(json!({ "cap": cap }))
            }
            "acp_status" => {
                let g = self.inner.lock().map_err(|_| "lock poisoned")?;
                Ok(json!({
                    "cap": g.acp_cap,
                    "hosts": [],
                    "runningTurns": g.running_turns,
                    "acpTurns": 0
                }))
            }
            "context_policy" => {
                if let Some(pol) = args.get("policy") {
                    if let Ok(mut g) = self.inner.lock() {
                        g.context_policy = pol.clone();
                    }
                }
                Ok(json!({ "ok": true }))
            }
            "context_usage" => Ok(json!({})),
            "list_sessions" => Ok(json!({ "sessions": [], "total": 0 })),
            "list_asks" => Ok(json!([])),
            "perm_list" => Ok(json!([])),
            "models_list" => Ok(json!({
                "models": self.config.get("models").cloned().unwrap_or_else(|| json!(["", "auto"])),
                "efforts": ["none", "low", "medium", "high", "xhigh", "max"],
                "source": "default"
            })),
            "work_types_list" => {
                let global = load_global_at(&self.sh_home);
                let mut list: Vec<Value> = global
                    .get("workTypes")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                list.push(json!({
                    "id": "repos",
                    "label": "Git repos",
                    "icon": "branch",
                    "kind": "list",
                    "source": "builtin",
                    "refreshMinutes": 30,
                    "budgetSeconds": 30,
                    "visibleInSimple": true,
                    "builtin": true,
                    "health": { "state": "ok", "at": now_epoch_ms() }
                }));
                list.push(json!({
                    "id": "other",
                    "label": "My items",
                    "icon": "bookmark",
                    "kind": "list",
                    "source": "builtin",
                    "refreshMinutes": 0,
                    "budgetSeconds": 30,
                    "visibleInSimple": false,
                    "builtin": true,
                    "health": { "state": "ok", "at": now_epoch_ms() }
                }));
                Ok(Value::Array(list))
            }
            // Explicitly no `quit` in `call` dispatcher (03 §3.3)
            other => Err(format!("unknown command: {other}")),
        }
    }
}

fn prune_older_than(dir: &Path, max_age: Duration) {
    let now = SystemTime::now();
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            if let Ok(modified) = meta.modified() {
                if let Ok(age) = now.duration_since(modified) {
                    if age > max_age {
                        if path.is_dir() {
                            let _ = fs::remove_dir_all(&path);
                        } else {
                            let _ = fs::remove_file(&path);
                        }
                    }
                }
            }
        }
    }
}

fn prune_connector_temps(connectors_dir: &Path, max_age: Duration) {
    let Ok(types) = fs::read_dir(connectors_dir) else {
        return;
    };
    for entry in types.flatten() {
        let tmp = entry.path().join("tmp");
        if tmp.is_dir() {
            prune_older_than(&tmp, max_age);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;
    use uuid::Uuid;

    fn make_core(tag: &str) -> (Core, PathBuf) {
        let root = std::env::temp_dir().join(format!("sh-core-{tag}-{}", Uuid::new_v4()));
        let sh_home = root.join("home");
        let ws = root.join("ws");
        fs::create_dir_all(&sh_home).unwrap();
        fs::create_dir_all(&ws).unwrap();
        let emit: EmitFn = Arc::new(|_| {});
        let core = Core::new(sh_home, ws, default_config(), emit);
        (core, root)
    }

    #[test]
    fn prd_06_call_dispatcher_rejects_quit_and_unknown_commands() {
        let (core, root) = make_core("dispatch");
        let err = core.dispatch("quit", json!({})).unwrap_err();
        assert_eq!(err, "unknown command: quit");
        let err2 = core.dispatch("no_such_cmd", json!({})).unwrap_err();
        assert_eq!(err2, "unknown command: no_such_cmd");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prd_06_budget_thread_local_scopes_and_restores() {
        assert_eq!(current_budget_secs(), 90);
        let inside = with_budget(600, || current_budget_secs());
        assert_eq!(inside, 600);
        assert_eq!(current_budget_secs(), 90);
    }

    #[test]
    fn prd_10_startup_creates_dirs_and_clears_asks_closed_marker() {
        let root = std::env::temp_dir().join(format!("sh-core-dirs-{}", Uuid::new_v4()));
        let sh_home = root.join("home");
        let ws = root.join("ws");
        let asks = ws.join(".simple-harness").join("asks");
        fs::create_dir_all(&asks).unwrap();
        fs::write(asks.join("closed"), b"1").unwrap();

        let core = Core::new(sh_home.clone(), ws.clone(), default_config(), Arc::new(|_| {}));
        assert!(sh_home.join("turns").is_dir());
        assert!(sh_home.join("attachments").is_dir());
        assert!(sh_home.join("cache").join("work").is_dir());
        assert!(!asks.join("closed").exists());

        let cfg = core.dispatch("get_config", json!({})).unwrap();
        assert_eq!(cfg["backend"], "rust");
        assert_eq!(cfg["engineId"], "agy");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prd_11_close_ack_and_idle_for_close() {
        let (core, root) = make_core("close");
        assert!(!core.is_close_acked());
        assert!(core.idle_for_close());
        core.dispatch("close_ack", json!({})).unwrap();
        assert!(core.is_close_acked());
        let _ = fs::remove_dir_all(&root);
    }
}
