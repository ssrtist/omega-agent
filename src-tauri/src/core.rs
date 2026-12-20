use crate::acp::{AcpPool, AcpTurnParams};
use crate::ask::AskManager;
use crate::config::{
    apply_set_config, atomic_write_json, default_workspace_root, expand_tilde, load_config_at,
    load_global_at, load_workspace_at, save_global_at, save_workspace_at,
};
use crate::connectors::{ConnectorRuntime, WorkTypeDef};
use crate::engine::agy::{AgyBackend, PrintTurnArgs};
use crate::engine::{EngineBackend, EngineResolveInfo};
use crate::models::{
    get_or_refresh_models, is_valid_agent_name, models_to_json, resolve_model_for_turn,
};
use crate::permask::PermBroker;
use crate::sessions;
use crate::shellperm;
use crate::shellrun::{kill_tree, valid_shell_key};
use crate::voice::VoiceManager;
use crate::workspace::{ensure_item_folder, load_mru, now_epoch_ms, workspace_name};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use uuid::Uuid;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnReq {
    pub prompt: String,
    pub policy: String,
    pub model: String,
    pub cwd: String,
    pub name: String,
    pub is_new: bool,
    pub engine: bool,
    pub now: bool,
    pub ask: String,
    #[serde(rename = "askTimeout")]
    pub ask_timeout: u64,
    pub acp: bool,
    pub agent: String,
    pub effort: String,
    pub context: String,
    pub conversation_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RunningTurn {
    pub pid: u32,
    pub steered: bool,
    pub cancelled_by_user: bool,
    pub conversation_id: Option<String>,
    pub engine: String, // "p" | "acp"
}

#[derive(Default)]
pub struct Inner {
    pub close_acked: bool,
    pub closing: bool,
    pub running: HashMap<String, RunningTurn>,
    pub queues: HashMap<String, VecDeque<TurnReq>>,
    pub qver: HashMap<String, u64>,
    pub red_sessions: HashSet<String>,
    pub hold_bypass: HashSet<String>,
    pub held_sessions: HashSet<String>,
    pub session_conv_ids: HashMap<String, String>,
    pub prev_external_locks: HashSet<String>,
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
    pub permask: PermBroker,
    pub ask_mgr: AskManager,
    pub acp_pool: AcpPool,
    pub voice: VoiceManager,
    pub connectors: Arc<ConnectorRuntime>,
    pub notify_tracker: Mutex<crate::triage::NewItemTracker>,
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
        let _ = fs::create_dir_all(sh_home.join("shell"));
        let _ = fs::create_dir_all(sh_home.join("permissions"));
        let _ = fs::create_dir_all(sh_home.join("acp"));
        let asks_dir = workspace.join(".omega").join("asks");
        let _ = fs::create_dir_all(&asks_dir);
        let _ = fs::remove_file(asks_dir.join("closed"));

        prune_older_than(&sh_home.join("turns"), Duration::from_secs(3 * 86_400));
        prune_older_than(&sh_home.join("logs"), Duration::from_secs(14 * 86_400));
        prune_connector_temps(&sh_home.join("connectors"), Duration::from_secs(15 * 60));

        let saved_perm_rules: Vec<String> = config
            .get("permissionRules")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let perm_timeout_min = config
            .get("permissionTimeoutMin")
            .and_then(|v| v.as_u64())
            .unwrap_or(2);
        let permask = PermBroker::new(
            sh_home.clone(),
            saved_perm_rules,
            perm_timeout_min,
            Arc::clone(&emit),
        );
        let ask_mgr = AskManager::new(asks_dir, sh_home.clone(), Arc::clone(&emit));
        let acp_pool = AcpPool::new(
            sh_home.clone(),
            8,
            permask.clone(),
            ask_mgr.clone(),
            Arc::clone(&emit),
        );
        let voice = VoiceManager::new(sh_home.clone(), Arc::clone(&emit));

        let conn_conc = config
            .get("connectorConcurrency")
            .and_then(|v| v.as_u64())
            .unwrap_or(4) as usize;
        let connectors = Arc::new(ConnectorRuntime::new(
            sh_home.clone(),
            workspace.clone(),
            conn_conc,
        ));

        // Seed persisted sessionId -> conversationId mappings from global.json once at startup
        let mut seeded_conv_ids = HashMap::new();
        let initial_global = load_global_at(&sh_home);
        if let Some(meta_obj) = initial_global.get("meta").and_then(|m| m.as_object()) {
            for (sid, entry) in meta_obj {
                if let Some(cid) = entry
                    .get("conversationId")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                {
                    seeded_conv_ids.insert(sid.clone(), cid.to_string());
                }
            }
        }

        Self {
            sh_home,
            workspace,
            config,
            engine,
            engine_info,
            emit,
            permask,
            ask_mgr,
            acp_pool,
            voice,
            connectors,
            notify_tracker: Mutex::new(crate::triage::NewItemTracker::default()),
            inner: Mutex::new(Inner {
                acp_cap: 8,
                session_conv_ids: seeded_conv_ids,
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
            .map(|g| g.running.is_empty() && g.queues.values().all(|q| q.is_empty()))
            .unwrap_or(true)
    }

    pub fn shutdown(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.closing = true;
        }
        self.acp_pool.shutdown_all();
        self.voice.shutdown();
        self.ask_mgr.stop();
        self.permask.stop();
        self.connectors.flush_expired_deletes(true);
    }

    fn queue_snapshot_locked(g: &Inner, id: &str) -> Value {
        let items: Vec<&TurnReq> = g
            .queues
            .get(id)
            .map(|q| q.iter().collect())
            .unwrap_or_default();
        let ver = g.qver.get(id).copied().unwrap_or(0);
        let running = g.running.contains_key(id);
        let held = g.held_sessions.contains(id);
        json!({
            "id": id,
            "items": items,
            "version": ver,
            "running": running,
            "held": held
        })
    }

    fn has_running_turns(&self) -> bool {
        let inner_running = self
            .inner
            .lock()
            .map(|g| !g.running.is_empty())
            .unwrap_or(false);
        let acp_running = self
            .acp_pool
            .status()
            .get("acpTurns")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            > 0;
        inner_running || acp_running
    }

    fn refresh_quota_and_record(&self, refresh: bool) -> Value {
        let payload = crate::quota::fetch_agy_quota(&self.engine_info.path, refresh);
        crate::accounts::update_active_profile_quota(
            &self.sh_home,
            crate::accounts::AGY_CRED_TARGET,
            &payload,
        );
        payload
    }

    fn start_account_login(&self, label: Option<String>) -> Result<Value, String> {
        let _ = crate::accounts::reconcile_accounts(&self.sh_home);
        let prev_fp = crate::accounts::inspect_active_cred(crate::accounts::AGY_CRED_TARGET)
            .map(|c| c.fingerprint);
        let launched = crate::doctor::launch_agy_login(&self.engine_info.path)?;

        static LOGIN_WATCH_GEN: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let my_gen = LOGIN_WATCH_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let sh_home = self.sh_home.clone();
        let config_clone = self.config.clone();
        let engine_clone = Arc::clone(&self.engine);
        let agy_path = self.engine_info.path.clone();
        let acp_pool = self.acp_pool.clone();
        let emit = std::sync::Arc::clone(&self.emit);

        std::thread::spawn(move || {
            for _ in 0..120 {
                std::thread::sleep(Duration::from_millis(1500));
                if LOGIN_WATCH_GEN.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
                    return;
                }
                let cur = crate::accounts::inspect_active_cred(crate::accounts::AGY_CRED_TARGET);
                let changed = match (&prev_fp, &cur) {
                    (None, Some(_)) => true,
                    (Some(p), Some(c)) => p != &c.fingerprint,
                    _ => false,
                };
                if changed {
                    let status = crate::accounts::save_current_account_with(
                        &sh_home,
                        crate::accounts::AGY_CRED_TARGET,
                        label.as_deref(),
                    )
                    .unwrap_or_else(|_| crate::accounts::reconcile_accounts(&sh_home));
                    acp_pool.end_all_idle();
                    crate::quota::invalidate_quota_cache(Some(&agy_path));
                    let quota = crate::quota::fetch_agy_quota(&agy_path, true);
                    crate::accounts::update_active_profile_quota(
                        &sh_home,
                        crate::accounts::AGY_CRED_TARGET,
                        &quota,
                    );
                    let refreshed_status = crate::accounts::reconcile_accounts(&sh_home);
                    let mcache = get_or_refresh_models(
                        &sh_home,
                        &config_clone,
                        engine_clone.as_ref(),
                        true,
                    );
                    (emit)(json!({
                        "kind": "models",
                        "models": mcache.models,
                        "efforts": mcache.efforts,
                        "at": mcache.at,
                        "source": mcache.source
                    }));
                    (emit)(json!({
                        "kind": "accounts-changed",
                        "status": refreshed_status,
                        "quota": quota,
                        "fromLogin": true,
                        "saved": status.get("activeEmail")
                    }));
                    return;
                }
            }
        });

        Ok(launched)
    }

    fn max_concurrent(&self) -> usize {
        self.config
            .get("maxConcurrent")
            .and_then(|v| v.as_u64())
            .unwrap_or(4)
            .max(1) as usize
    }

    fn policy_flags(&self, policy: &str) -> Vec<String> {
        let policies = self.config.get("policies").and_then(|v| v.as_object());
        if let Some(arr) = policies
            .and_then(|m| m.get(policy))
            .and_then(|v| v.as_array())
        {
            return arr
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect();
        }
        // Unknown policy defaults to read-only (03 §4.2)
        vec!["--mode".into(), "plan".into(), "--sandbox".into()]
    }

    /// Start next eligible queued turns up to `maxConcurrent` (03 §4.1).
    pub fn kick(self: &Arc<Self>) {
        let mut to_start: Vec<(String, TurnReq)> = Vec::new();
        let mut emit_after: Vec<Value> = Vec::new();
        let max_c = self.max_concurrent();

        {
            let Ok(mut g) = self.inner.lock() else {
                return;
            };
            if g.closing {
                return;
            }
            let session_ids: Vec<String> = g.queues.keys().cloned().collect();
            for sid in session_ids {
                if g.running.len() >= max_c {
                    break;
                }
                if g.running.contains_key(&sid) {
                    continue;
                }
                let Some(front) = g.queues.get(&sid).and_then(|q| q.front()) else {
                    continue;
                };
                if g.red_sessions.contains(&sid) && !front.now && !g.hold_bypass.contains(&sid) {
                    if g.held_sessions.insert(sid.clone()) {
                        emit_after.push(json!({ "kind": "hold", "id": sid }));
                    }
                    continue;
                }
                let Some(mut req) = g.queues.get_mut(&sid).and_then(|q| q.pop_front()) else {
                    continue;
                };
                g.held_sessions.remove(&sid);
                let v = g.qver.entry(sid.clone()).or_insert(0);
                *v += 1;

                // Attach known Antigravity conversation ID for follow-up turns
                if req.conversation_id.is_none() {
                    if let Some(cid) = g.session_conv_ids.get(&sid) {
                        req.conversation_id = Some(cid.clone());
                    } else if !req.is_new && sessions::transcript_path(&sid).is_file() {
                        req.conversation_id = Some(sid.clone());
                    }
                }

                // ENG-04 routing: Scoped always runs on ACP; ACP sessions run on ACP unless unattended.
                let use_acp = req.policy == "scoped" || (req.acp && req.ask != "unattended");
                g.running.insert(
                    sid.clone(),
                    RunningTurn {
                        pid: 0,
                        steered: false,
                        cancelled_by_user: false,
                        conversation_id: req.conversation_id.clone(),
                        engine: if use_acp { "acp".into() } else { "p".into() },
                    },
                );
                emit_after.push(json!({
                    "kind": "queue",
                    "id": sid,
                    "queue": Self::queue_snapshot_locked(&g, &sid)
                }));
                to_start.push((sid, req));
            }
        }

        for ev in emit_after {
            self.emit_event(ev);
        }

        for (sid, req) in to_start {
            let use_acp = req.policy == "scoped" || (req.acp && req.ask != "unattended");
            let core_arc = Arc::clone(self);
            std::thread::spawn(move || {
                if use_acp {
                    core_arc.run_turn_acp(sid, req);
                } else {
                    // ENG-01: Classic turn ends any warm ACP host first (never two writers)
                    core_arc.acp_pool.remove_and_shutdown(&sid);
                    core_arc.run_turn_agy_p(sid, req);
                }
            });
        }
    }

    fn run_turn_acp(self: Arc<Self>, sid: String, req: TurnReq) {
        let exe = self.engine_info.path.clone();
        let policy_flags = self.policy_flags(&req.policy);
        let models_cache =
            get_or_refresh_models(&self.sh_home, &self.config, self.engine.as_ref(), false);
        let resolved_model = resolve_model_for_turn(
            Some(&req.model),
            Some(&req.effort),
            req.is_new,
            &models_cache,
        );
        if resolved_model.fell_back {
            self.emit_event(json!({
                "kind": "model-fallback",
                "model": req.model,
                "where": "turn",
                "id": sid
            }));
        }

        let cwd = if !req.cwd.is_empty() && Path::new(&req.cwd).is_dir() {
            PathBuf::from(&req.cwd)
        } else if self.workspace.is_dir() {
            self.workspace.clone()
        } else {
            crate::config::user_home()
        };

        let glob_now = load_global_at(&self.sh_home);
        let standing_global = glob_now
            .get("instructions")
            .and_then(|i| i.get("global"))
            .and_then(|gl| gl.get("standing"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let net_rec = glob_now
            .get("networkRecovery")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let parallel_tools = glob_now
            .get("encourageParallelTools")
            .and_then(|v| v.as_bool())
            .unwrap_or_else(|| {
                self.config
                    .get("encourageParallelTools")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true)
            });
        let has_item_snap = cwd.join("item.json").is_file();
        let sys_append = crate::profiles::build_engine_system_prompt_append(
            req.engine,
            net_rec,
            parallel_tools,
            &req.ask,
            &req.policy,
            has_item_snap,
            standing_global,
        );
        let standing_hash = crate::secrets::sha256_hex(sys_append.as_bytes())[..16].to_string();

        let acp_params = AcpTurnParams {
            sid: sid.clone(),
            conversation_id: req.conversation_id.clone(),
            prompt: req.prompt.clone(),
            cwd,
            policy: req.policy.clone(),
            policy_flags,
            model: resolved_model.acp_model.clone(),
            effort: resolved_model.effort.clone(),
            agent: if is_valid_agent_name(&req.agent) {
                req.agent.clone()
            } else {
                String::new()
            },
            ask_mode: req.ask.clone(),
            ask_timeout_s: req.ask_timeout.max(5),
            unattended: req.ask == "unattended",
            engine_rule: req.engine,
            standing_hash,
            system_prompt_append: if sys_append.is_empty() { None } else { Some(sys_append) },
        };

        let host = match self.acp_pool.acquire(&exe, &acp_params) {
            Ok(h) => h,
            Err(reason) => {
                // ENG-07: ACP start failure -> warn and fall back to agy -p; session stays ACP
                self.emit_event(json!({
                    "kind": "acp-fallback",
                    "id": sid,
                    "reason": reason
                }));
                if let Ok(mut g) = self.inner.lock() {
                    if let Some(rt) = g.running.get_mut(&sid) {
                        rt.engine = "p".into();
                    }
                }
                self.run_turn_agy_p(sid, req);
                return;
            }
        };

        if let Ok(mut g) = self.inner.lock() {
            if let Some(rt) = g.running.get_mut(&sid) {
                rt.pid = host.pid;
                if let Some(cid) = host.conversation_id() {
                    rt.conversation_id = Some(cid.clone());
                    g.session_conv_ids.insert(sid.clone(), cid);
                }
            }
        }

        self.emit_event(json!({
            "kind": "start",
            "id": sid,
            "engine": "acp",
            "pid": host.pid,
            "cwd": acp_params.cwd.to_string_lossy().to_string()
        }));

        match host.run_prompt(&acp_params) {
            Ok(res) => {
                if let Ok(mut g) = self.inner.lock() {
                    g.session_conv_ids
                        .insert(sid.clone(), res.conversation_id.clone());
                }
                if !res.final_text.is_empty() {
                    self.emit_event(json!({
                        "kind": "stream",
                        "id": sid,
                        "conversationId": res.conversation_id,
                        "events": [{
                            "id": format!("acp-final-{}", now_epoch_ms()),
                            "type": "assistant.message",
                            "timestamp": format!("{}", now_epoch_ms() / 1000),
                            "data": {
                                "content": res.final_text,
                                "model": acp_params.model
                            }
                        }]
                    }));
                }
                if host.should_close_after() {
                    self.acp_pool.remove_and_shutdown(&sid);
                }
                self.finish_turn(
                    &sid,
                    0,
                    res.usage,
                    String::new(),
                    Some(res.conversation_id),
                );
            }
            Err(err) => {
                if !host.is_alive() || host.should_close_after() {
                    self.acp_pool.remove_and_shutdown(&sid);
                }
                self.finish_turn(&sid, 1, None, err, host.conversation_id());
            }
        }
    }

    fn run_turn_agy_p(self: Arc<Self>, sid: String, req: TurnReq) {
        let exe = self.engine_info.path.clone();
        let policy_flags = self.policy_flags(&req.policy);
        let models_cache = get_or_refresh_models(&self.sh_home, &self.config, self.engine.as_ref(), false);
        let resolved_model = resolve_model_for_turn(
            Some(&req.model),
            Some(&req.effort),
            req.is_new,
            &models_cache,
        );
        if resolved_model.fell_back {
            self.emit_event(json!({
                "kind": "model-fallback",
                "model": req.model,
                "where": "turn",
                "id": sid
            }));
        }

        let argv = AgyBackend::build_print_args(&PrintTurnArgs {
            prompt: req.prompt.clone(),
            conversation_id: req.conversation_id.clone(),
            policy: req.policy.clone(),
            policy_flags,
            model: resolved_model.cli_model,
            effort: resolved_model.cli_effort,
            agent: if req.agent.is_empty() || !is_valid_agent_name(&req.agent) {
                None
            } else {
                Some(req.agent.clone())
            },
        });

        let cwd = if !req.cwd.is_empty() && Path::new(&req.cwd).is_dir() {
            PathBuf::from(&req.cwd)
        } else if self.workspace.is_dir() {
            self.workspace.clone()
        } else {
            crate::config::user_home()
        };

        let stamp = now_epoch_ms();
        let out_path = self.sh_home.join("turns").join(format!("{sid}-{stamp}.out.jsonl"));
        let err_path = self.sh_home.join("turns").join(format!("{sid}-{stamp}.err.log"));

        let out_file = match File::create(&out_path) {
            Ok(f) => f,
            Err(e) => {
                self.finish_turn(&sid, -1, None, format!("create turn log failed: {e}"), None);
                return;
            }
        };
        let err_file = match File::create(&err_path) {
            Ok(f) => f,
            Err(e) => {
                self.finish_turn(&sid, -1, None, format!("create err log failed: {e}"), None);
                return;
            }
        };

        let mut cmd = Command::new(&exe);
        cmd.args(&argv)
            .current_dir(&cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::from(out_file))
            .stderr(Stdio::from(err_file))
            .env("SH_SESSION_ID", &sid)
            .env("SH_ASK_DIR", self.workspace.join(".omega").join("asks"))
            .env("SH_ASK_MODE", &req.ask)
            .env("SH_ASK_TIMEOUT", req.ask_timeout.to_string());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                self.finish_turn(
                    &sid,
                    -1,
                    None,
                    format!("Could not start Antigravity CLI ({exe}): {e}"),
                    None,
                );
                return;
            }
        };

        let pid = child.id();
        if let Ok(mut g) = self.inner.lock() {
            if let Some(rt) = g.running.get_mut(&sid) {
                rt.pid = pid;
            }
        }

        let prompt_preview: String = req.prompt.chars().take(200).collect();
        self.emit_event(json!({
            "kind": "start",
            "id": sid,
            "pid": pid,
            "policy": req.policy,
            "cwd": cwd.to_string_lossy().to_string(),
            "prompt": prompt_preview,
            "engine": "p"
        }));

        // Tail stdout file every 80 ms (03 §4.2)
        let mut read_offset: u64 = 0;
        let mut seq: usize = 0;
        let mut last_usage: Option<Value> = None;
        let mut learned_cid: Option<String> = req.conversation_id.clone();

        let exit_code: i32 = loop {
            self.tail_out_file(&sid, &out_path, &mut read_offset, &mut seq, &mut last_usage, &mut learned_cid);
            match child.try_wait() {
                Ok(Some(status)) => break status.code().unwrap_or(-1),
                Ok(None) => std::thread::sleep(Duration::from_millis(80)),
                Err(_) => break -1,
            }
        };

        // Final drain after exit
        self.tail_out_file(&sid, &out_path, &mut read_offset, &mut seq, &mut last_usage, &mut learned_cid);

        let stderr_tail = fs::read_to_string(&err_path)
            .ok()
            .map(|s| {
                let chars: Vec<char> = s.chars().collect();
                if chars.len() > 2000 {
                    chars[chars.len() - 2000..].iter().collect()
                } else {
                    s
                }
            })
            .unwrap_or_default();

        self.finish_turn(&sid, exit_code, last_usage, stderr_tail, learned_cid);
    }

    fn tail_out_file(
        &self,
        sid: &str,
        out_path: &Path,
        offset: &mut u64,
        seq: &mut usize,
        last_usage: &mut Option<Value>,
        learned_cid: &mut Option<String>,
    ) {
        let Ok(mut f) = File::open(out_path) else {
            return;
        };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len <= *offset {
            return;
        }
        if f.seek(SeekFrom::Start(*offset)).is_err() {
            return;
        }
        let mut buf = Vec::new();
        if f.read_to_end(&mut buf).is_err() || buf.is_empty() {
            return;
        }
        let Some(last_nl) = buf.iter().rposition(|&b| b == b'\n') else {
            return;
        };
        *offset += (last_nl + 1) as u64;
        let chunk = String::from_utf8_lossy(&buf[..=last_nl]);
        let mut batch = Vec::new();

        for line in chunk.lines() {
            *seq += 1;
            if let Some(parsed) = AgyBackend::parse_stream_json_line(line, *seq) {
                if let Some(cid) = parsed.conversation_id {
                    if learned_cid.as_deref() != Some(cid.as_str()) {
                        *learned_cid = Some(cid.clone());
                        if let Ok(mut g) = self.inner.lock() {
                            g.session_conv_ids.insert(sid.to_string(), cid.clone());
                            if let Some(rt) = g.running.get_mut(sid) {
                                rt.conversation_id = Some(cid);
                            }
                        }
                    }
                }
                if let Some(u) = parsed.result_usage {
                    *last_usage = Some(u);
                }
                batch.extend(parsed.events);
            }
        }

        if !batch.is_empty() {
            self.emit_event(json!({
                "kind": "stream",
                "id": sid,
                "conversationId": learned_cid,
                "events": batch
            }));
        }
    }

    fn finish_turn(
        self: &Arc<Self>,
        sid: &str,
        exit_code: i32,
        usage: Option<Value>,
        stderr: String,
        learned_cid: Option<String>,
    ) {
        let (steered, cancelled_by_user, q_snap) = {
            let Ok(mut g) = self.inner.lock() else {
                return;
            };
            let rt = g.running.remove(sid);
            g.hold_bypass.remove(sid);
            let steered = rt.as_ref().is_some_and(|r| r.steered);
            let cancelled = rt.as_ref().is_some_and(|r| r.cancelled_by_user);
            let q = Self::queue_snapshot_locked(&g, sid);
            (steered, cancelled, q)
        };

        // ENG-18: withdraw open questions when turn finishes
        self.ask_mgr.finish_turn(
            sid,
            if cancelled_by_user {
                "the turn was stopped"
            } else {
                "the turn ended"
            },
        );

        self.emit_event(json!({
            "kind": "end",
            "id": sid,
            "conversationId": learned_cid,
            "exitCode": exit_code,
            "usage": usage,
            "stderr": if steered || cancelled_by_user { String::new() } else { stderr },
            "steered": steered,
            "cancelled": cancelled_by_user
        }));
        self.emit_event(json!({
            "kind": "queue",
            "id": sid,
            "queue": q_snap
        }));

        self.kick();
    }

    /// Single generic `call(cmd, args)` IPC dispatcher (03 §3.2, §3.3).
    pub fn dispatch(self: &Arc<Self>, cmd: &str, args: Value) -> Result<Value, String> {
        let budget = match cmd {
            "doctor_run" | "update_check" | "update_install" | "skill_install" => 600,
            _ => 90,
        };
        with_budget(budget, || self.dispatch_inner(cmd, args))
    }

    fn dispatch_inner(self: &Arc<Self>, cmd: &str, args: Value) -> Result<Value, String> {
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
                    obj.insert(
                        "setupMode".into(),
                        json!(std::env::var("SH_LAUNCH_SETUP").ok().as_deref() == Some("1")),
                    );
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
                atomic_write_json(&self.sh_home.join("config.json"), &cfg)?;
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
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or(key);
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
                    "productName": "Omega Agent",
                    "fullName": "Omega Agent - Unified AI Session Manager",
                    "shortName": "omega",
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
                    let marker = self.workspace.join(".omega").join("asks").join("closed");
                    let _ = fs::write(&marker, b"1");
                    self.ask_mgr.skip_all(
                        "Omega Agent was closed, so nobody can answer; the turn keeps running",
                    );
                }
                Ok(json!({ "closing": on, "asksClosed": asks_closed }))
            }
            // ---- Sessions / Turns / Queue (M2) ----
            "list_sessions" => {
                let limit = args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or_else(|| {
                        self.config
                            .get("sessionListLimit")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(150) as usize
                    });
                let query = args.get("query").and_then(|v| v.as_str());
                let global = load_global_at(&self.sh_home);
                let global_meta = global.get("meta").cloned().unwrap_or_else(|| json!({}));
                let mut pinned: HashSet<String> = global
                    .get("pinnedSessions")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();
                if let Some(extra) = args.get("ids").and_then(|v| v.as_array()) {
                    for v in extra {
                        if let Some(s) = v.as_str() {
                            pinned.insert(s.to_string());
                        }
                    }
                }
                let (running_ids, queued_counts) = {
                    let g = self.inner.lock().map_err(|_| "lock poisoned")?;
                    let r: HashSet<String> = g.running.keys().cloned().collect();
                    let q: HashMap<String, usize> = g
                        .queues
                        .iter()
                        .map(|(k, v)| (k.clone(), v.len()))
                        .collect();
                    (r, q)
                };
                Ok(sessions::list_sessions(
                    &self.config,
                    &global_meta,
                    &running_ids,
                    &queued_counts,
                    limit,
                    &pinned,
                    query,
                ))
            }
            "read_events" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                let offset = args.get("offset").and_then(|v| v.as_u64());
                let before = args.get("before").and_then(|v| v.as_u64());
                let max_bytes = args.get("maxBytes").and_then(|v| v.as_u64());
                let real_id = self
                    .inner
                    .lock()
                    .ok()
                    .and_then(|g| g.session_conv_ids.get(id).cloned())
                    .or_else(|| {
                        let global = load_global_at(&self.sh_home);
                        let cid = global
                            .get("meta")
                            .and_then(|m| m.get(id))
                            .and_then(|entry| entry.get("conversationId"))
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| s.to_string());
                        if let Some(ref c) = cid {
                            if let Ok(mut g) = self.inner.lock() {
                                g.session_conv_ids.insert(id.to_string(), c.clone());
                            }
                        } else if let Ok(mut g) = self.inner.lock() {
                            g.session_conv_ids.insert(id.to_string(), id.to_string());
                        }
                        cid
                    })
                    .unwrap_or_else(|| id.to_string());
                Ok(sessions::read_events(&real_id, offset, before, max_bytes))
            }
            "search_sessions" => {
                let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let role = args.get("role").and_then(|v| v.as_str());
                let max_sessions = args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20) as usize;
                let global = load_global_at(&self.sh_home);
                let global_meta = global.get("meta").cloned().unwrap_or_else(|| json!({}));
                let hits = sessions::search_sessions(query, role, &global_meta, max_sessions);
                serde_json::to_value(hits).map_err(|e| e.to_string())
            }
            "send_prompt" => {
                let prompt = args
                    .get("prompt")
                    .and_then(|v| v.as_str())
                    .ok_or("missing prompt")?
                    .to_string();
                let explicit_id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string());
                let is_new = explicit_id.is_none();
                let sid = explicit_id.unwrap_or_else(|| Uuid::new_v4().to_string());
                let policy = args
                    .get("policy")
                    .and_then(|v| v.as_str())
                    .unwrap_or_else(|| {
                        self.config
                            .get("defaultPolicy")
                            .and_then(|v| v.as_str())
                            .unwrap_or("allow-all")
                    })
                    .to_string();
                let model = args
                    .get("model")
                    .and_then(|v| v.as_str())
                    .unwrap_or("auto")
                    .to_string();
                let cwd = args
                    .get("cwd")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| self.workspace.to_string_lossy().to_string());
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .replace('"', "'")
                    .chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect::<String>();
                let agent = args
                    .get("agent")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let effort = args
                    .get("effort")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let req = TurnReq {
                    prompt,
                    policy,
                    model,
                    cwd,
                    name,
                    is_new,
                    engine: args.get("engine").and_then(|v| v.as_bool()).unwrap_or(true),
                    now: args.get("now").and_then(|v| v.as_bool()).unwrap_or(true),
                    ask: args
                        .get("ask")
                        .and_then(|v| v.as_str())
                        .unwrap_or("on")
                        .to_string(),
                    ask_timeout: args
                        .get("askTimeout")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(1800)
                        .max(5),
                    acp: args.get("acp").and_then(|v| v.as_bool()).unwrap_or(false),
                    agent,
                    effort,
                    context: args
                        .get("context")
                        .and_then(|v| v.as_str())
                        .unwrap_or("long")
                        .to_string(),
                    conversation_id: args
                        .get("conversationId")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                };

                let (position, q_snap) = {
                    let mut g = self.inner.lock().map_err(|_| "lock poisoned")?;
                    let q = g.queues.entry(sid.clone()).or_default();
                    q.push_back(req);
                    let pos = q.len();
                    let v = g.qver.entry(sid.clone()).or_insert(0);
                    *v += 1;
                    let snap = Self::queue_snapshot_locked(&g, &sid);
                    (pos, snap)
                };

                self.emit_event(json!({ "kind": "queue", "id": sid, "queue": q_snap }));
                self.emit_event(json!({ "kind": "queued", "id": sid, "position": position }));
                self.kick();

                Ok(json!({ "id": sid, "position": position }))
            }
            "cancel_turn" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                let info = {
                    let mut g = self.inner.lock().map_err(|_| "lock poisoned")?;
                    if let Some(rt) = g.running.get_mut(id) {
                        rt.cancelled_by_user = true;
                        Some((rt.pid, rt.engine.clone()))
                    } else {
                        None
                    }
                };
                self.ask_mgr.finish_turn(id, "the turn was stopped");
                if let Some((pid, eng)) = info {
                    if eng == "acp" {
                        if let Some(host) = self.acp_pool.get(id) {
                            host.cancel();
                        }
                    } else if pid > 0 {
                        kill_tree(pid);
                    }
                    Ok(json!({ "cancelled": true }))
                } else {
                    Ok(json!({ "cancelled": false }))
                }
            }
            "steer_turn" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                let text = args
                    .get("text")
                    .and_then(|v| v.as_str())
                    .ok_or("missing steer text")?;
                let step = args.get("step").and_then(|v| v.as_u64()).unwrap_or(1);
                let recover = args.get("recover").and_then(|v| v.as_str()).unwrap_or("");

                // If running on warm ACP host, steer natively via second session/prompt (`03 §4.5`)
                let is_acp_running = self
                    .inner
                    .lock()
                    .ok()
                    .and_then(|g| g.running.get(id).map(|r| r.engine == "acp"))
                    .unwrap_or(false);
                if is_acp_running {
                    if let Some(host) = self.acp_pool.get(id) {
                        host.steer(text)?;
                        return Ok(json!({ "sent": true, "engine": "acp" }));
                    }
                }

                let mut steer_prompt = format!(
                    "Correction to my previous request (the turn was stopped after step {step}): {text}. Continue from where you were."
                );
                if !recover.is_empty() {
                    steer_prompt.push_str("\n\n");
                    steer_prompt.push_str(recover);
                }

                let (pid_to_kill, q_snap) = {
                    let mut g = self.inner.lock().map_err(|_| "lock poisoned")?;
                    let Some(rt) = g.running.get_mut(id) else {
                        return Ok(json!({ "sent": false, "reason": "no turn running" }));
                    };
                    rt.steered = true;
                    let pid = rt.pid;
                    let cid = rt.conversation_id.clone();
                    let req = TurnReq {
                        prompt: steer_prompt,
                        policy: self
                            .config
                            .get("defaultPolicy")
                            .and_then(|v| v.as_str())
                            .unwrap_or("allow-all")
                            .to_string(),
                        model: "auto".to_string(),
                        cwd: self.workspace.to_string_lossy().to_string(),
                        name: String::new(),
                        is_new: false,
                        engine: true,
                        now: true,
                        ask: "on".to_string(),
                        ask_timeout: 1800,
                        acp: false,
                        agent: String::new(),
                        effort: String::new(),
                        context: "long".to_string(),
                        conversation_id: cid,
                    };
                    g.queues.entry(id.to_string()).or_default().push_front(req);
                    let v = g.qver.entry(id.to_string()).or_insert(0);
                    *v += 1;
                    (pid, Self::queue_snapshot_locked(&g, id))
                };

                self.emit_event(json!({ "kind": "steer", "id": id, "engine": "p" }));
                self.emit_event(json!({ "kind": "queue", "id": id, "queue": q_snap }));
                if pid_to_kill > 0 {
                    kill_tree(pid_to_kill);
                }
                Ok(json!({ "sent": true, "engine": "p" }))
            }
            "turn_alive" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                let g = self.inner.lock().map_err(|_| "lock poisoned")?;
                let pids: Vec<u32> = g
                    .running
                    .get(id)
                    .map(|r| if r.pid > 0 { vec![r.pid] } else { vec![] })
                    .unwrap_or_default();
                Ok(json!({
                    "running": g.running.contains_key(id),
                    "pids": pids
                }))
            }
            "get_queue" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                let g = self.inner.lock().map_err(|_| "lock poisoned")?;
                Ok(Self::queue_snapshot_locked(&g, id))
            }
            "set_queue" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                let version = args
                    .get("version")
                    .and_then(|v| v.as_u64())
                    .ok_or("missing version")?;
                let items: Vec<TurnReq> = serde_json::from_value(
                    args.get("items").cloned().unwrap_or_else(|| json!([])),
                )
                .map_err(|e| format!("invalid queue items: {e}"))?;

                let snap = {
                    let mut g = self.inner.lock().map_err(|_| "lock poisoned")?;
                    let cur_v = g.qver.get(id).copied().unwrap_or(0);
                    if cur_v != version {
                        return Err("the queue changed while you were editing it".into());
                    }
                    g.queues.insert(id.to_string(), VecDeque::from(items));
                    g.qver.insert(id.to_string(), cur_v + 1);
                    Self::queue_snapshot_locked(&g, id)
                };
                self.emit_event(json!({ "kind": "queue", "id": id, "queue": snap }));
                Ok(snap)
            }
            "clear_queue" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                let snap = {
                    let mut g = self.inner.lock().map_err(|_| "lock poisoned")?;
                    g.queues.remove(id);
                    let v = g.qver.entry(id.to_string()).or_insert(0);
                    *v += 1;
                    Self::queue_snapshot_locked(&g, id)
                };
                self.emit_event(json!({ "kind": "queue", "id": id, "queue": snap }));
                Ok(snap)
            }
            "move_queue" => {
                let from = args.get("from").and_then(|v| v.as_str()).ok_or("missing from")?;
                let to = args.get("to").and_then(|v| v.as_str()).ok_or("missing to")?;
                let (s_from, s_to) = {
                    let mut g = self.inner.lock().map_err(|_| "lock poisoned")?;
                    let moved = g.queues.remove(from).unwrap_or_default();
                    g.queues.entry(to.to_string()).or_default().extend(moved);
                    *g.qver.entry(from.to_string()).or_insert(0) += 1;
                    *g.qver.entry(to.to_string()).or_insert(0) += 1;
                    (
                        Self::queue_snapshot_locked(&g, from),
                        Self::queue_snapshot_locked(&g, to),
                    )
                };
                self.emit_event(json!({ "kind": "queue", "id": from, "queue": s_from }));
                self.emit_event(json!({ "kind": "queue", "id": to, "queue": s_to }));
                self.kick();
                Ok(json!({ "moved": true }))
            }
            "release_hold" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                if let Ok(mut g) = self.inner.lock() {
                    g.hold_bypass.insert(id.to_string());
                    g.held_sessions.remove(id);
                }
                self.kick();
                Ok(json!({ "released": true }))
            }
            "context_mark" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                let red = args.get("red").and_then(|v| v.as_bool()).unwrap_or(false);
                if let Ok(mut g) = self.inner.lock() {
                    if red {
                        g.red_sessions.insert(id.to_string());
                    } else {
                        g.red_sessions.remove(id);
                        g.held_sessions.remove(id);
                    }
                }
                if !red {
                    self.kick();
                }
                Ok(json!({ "red": red }))
            }
            "shell_blocks_get" => {
                let key = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                if !valid_shell_key(key) {
                    return Err("invalid shell block key".into());
                }
                let path = self.sh_home.join("shell").join(format!("{key}.json"));
                let blocks = fs::read_to_string(&path)
                    .ok()
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                    .unwrap_or_else(|| json!([]));
                Ok(blocks)
            }
            "shell_blocks_save" => {
                let key = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                if !valid_shell_key(key) {
                    return Err("invalid shell block key".into());
                }
                let mut blocks = args
                    .get("blocks")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                if blocks.len() > 50 {
                    let start = blocks.len() - 50;
                    blocks = blocks[start..].to_vec();
                }
                // Cap per-block output at 64 KB (CNV-12)
                for blk in &mut blocks {
                    if let Some(out) = blk.get("output").and_then(|v| v.as_str()) {
                        if out.len() > 65_536 {
                            let clipped: String = out.chars().take(65_536).collect();
                            blk["output"] = Value::String(clipped);
                            blk["truncated"] = Value::Bool(true);
                        }
                    }
                }
                let path = self.sh_home.join("shell").join(format!("{key}.json"));
                atomic_write_json(&path, &Value::Array(blocks))?;
                Ok(json!({ "saved": true }))
            }
            "save_attachment" => {
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("attachment.bin");
                let data_b64 = args
                    .get("dataBase64")
                    .and_then(|v| v.as_str())
                    .ok_or("missing dataBase64")?;
                let bytes = B64
                    .decode(data_b64)
                    .map_err(|e| format!("invalid base64: {e}"))?;
                let safe_name: String = name
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .take(80)
                    .collect();
                let dest = self
                    .sh_home
                    .join("attachments")
                    .join(format!("{}-{safe_name}", now_epoch_ms()));
                fs::write(&dest, &bytes).map_err(|e| format!("write attachment: {e}"))?;
                Ok(json!({
                    "path": dest.to_string_lossy().to_string(),
                    "size": bytes.len()
                }))
            }
            "runtime" => {
                let max_c = self.max_concurrent();
                let g = self.inner.lock().map_err(|_| "lock poisoned")?;
                let mut q_previews = serde_json::Map::new();
                for (k, q) in &g.queues {
                    if !q.is_empty() {
                        let arr: Vec<Value> = q
                            .iter()
                            .map(|r| Value::String(r.prompt.chars().take(120).collect()))
                            .collect();
                        q_previews.insert(k.clone(), Value::Array(arr));
                    }
                }
                Ok(json!({
                    "running": g.running.len(),
                    "queues": q_previews,
                    "maxConcurrent": max_c
                }))
            }
            "acp_config" => {
                let cap = args
                    .get("cap")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(8)
                    .clamp(1, 64) as usize;
                let set = self.acp_pool.set_cap(cap);
                if let Ok(mut g) = self.inner.lock() {
                    g.acp_cap = set as u32;
                }
                Ok(json!({ "cap": set }))
            }
            "acp_status" => {
                let mut st = self.acp_pool.status();
                let running_turns = self.inner.lock().map(|g| g.running.len()).unwrap_or(0);
                st["runningTurns"] = json!(running_turns);
                Ok(st)
            }
            "acp_close" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                self.acp_pool.close_tab(id);
                Ok(json!({ "ok": true }))
            }
            "acp_keep" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                self.acp_pool.keep_tab(id);
                Ok(json!({ "ok": true }))
            }
            "acp_end_all" => {
                let ended = self.acp_pool.end_all_idle();
                Ok(json!({ "ended": ended }))
            }
            "acp_handshake" => crate::acp::handshake(&self.engine_info.path),
            "voice_status" => {
                let global = load_global_at(&self.sh_home);
                let py = args
                    .get("pythonPath")
                    .and_then(|v| v.as_str())
                    .or_else(|| global.get("voicePythonPath").and_then(|v| v.as_str()));
                Ok(self.voice.status(py))
            }
            "voice_start" => {
                let sid = args.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let global = load_global_at(&self.sh_home);
                let mode = args
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .or_else(|| global.get("voiceEngine").and_then(|v| v.as_str()))
                    .unwrap_or("auto");
                let py = args
                    .get("pythonPath")
                    .and_then(|v| v.as_str())
                    .or_else(|| global.get("voicePythonPath").and_then(|v| v.as_str()));
                self.voice.start(sid, mode, py)
            }
            "voice_stop" => self.voice.stop(),
            "external_locks" => {
                let own_pids = self.acp_pool.active_pids();
                let locks = sessions::detect_external_agy_locks(&own_pids);
                let cur_cids: HashSet<String> = locks.keys().cloned().collect();
                let released: Vec<String> = if let Ok(mut g) = self.inner.lock() {
                    let prev = std::mem::replace(&mut g.prev_external_locks, cur_cids.clone());
                    prev.into_iter().filter(|cid| !cur_cids.contains(cid)).collect()
                } else {
                    Vec::new()
                };
                for cid in released {
                    self.acp_pool.recycle_by_conversation_id(&cid);
                }
                Ok(json!({ "locks": locks }))
            }
            // ---- Permissions broker (M3: PRM-04..09) ----
            "perm_list" => Ok(json!(self.permask.list_open())),
            "perm_attend" => {
                let ids: Vec<String> = args
                    .get("ids")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                self.permask.attend(&ids);
                Ok(json!({ "ok": true }))
            }
            "answer_permission" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                let request_id = args
                    .get("requestId")
                    .and_then(|v| v.as_str())
                    .ok_or("missing requestId")?;
                let choice = args
                    .get("choice")
                    .and_then(|v| v.as_str())
                    .ok_or("missing choice")?;
                let always_prefix = args.get("alwaysPrefix").and_then(|v| v.as_str());
                let scoped_flags = self.policy_flags("scoped");
                let split = shellperm::acp_args(&scoped_flags, &[], true);
                let rec = self.permask.answer(
                    id,
                    request_id,
                    choice,
                    always_prefix,
                    &split.rules.deny,
                )?;
                Ok(serde_json::to_value(rec).unwrap_or(json!({ "ok": true })))
            }
            "perm_rules_list" => Ok(json!({
                "readOnly": shellperm::CLASSIC_READ_ONLY,
                "saved": self.permask.saved_rules(),
                "alwaysDenied": ["git push"]
            })),
            "perm_rule_remove" => {
                let prefix = args
                    .get("prefix")
                    .and_then(|v| v.as_str())
                    .ok_or("missing prefix")?;
                let rules = self.permask.remove_saved_rule(prefix)?;
                Ok(json!({ "rules": rules }))
            }
            "perm_recent" => Ok(json!(self.permask.recent_timeouts())),
            "perm_timeout_set" => {
                let mins = args.get("minutes").and_then(|v| v.as_u64()).unwrap_or(2);
                self.permask.set_timeout_min(mins);
                Ok(json!({ "minutes": mins.clamp(1, 60) }))
            }
            // ---- Questions / Inbox / Relays (M3: ASK-*, INB-*, RLY-*) ----
            "list_asks" => {
                let sid = args.get("id").and_then(|v| v.as_str());
                Ok(json!(self.ask_mgr.list_asks(sid)))
            }
            "answer_ask" => {
                let rid = args
                    .get("rid")
                    .and_then(|v| v.as_str())
                    .ok_or("missing rid")?;
                let answer = args.get("answer").and_then(|v| v.as_str()).unwrap_or("");
                self.ask_mgr.answer_ask(rid, answer)?;
                Ok(json!({ "ok": true }))
            }
            "skip_ask" => {
                let rid = args
                    .get("rid")
                    .and_then(|v| v.as_str())
                    .ok_or("missing rid")?;
                let reason = args
                    .get("reason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("skipped by the user");
                self.ask_mgr.skip_ask(rid, reason)?;
                Ok(json!({ "ok": true }))
            }
            "inbox_post" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                let mid = args
                    .get("mid")
                    .and_then(|v| v.as_str())
                    .ok_or("missing mid")?;
                let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
                let update = args.get("update").and_then(|v| v.as_bool()).unwrap_or(false);
                let msgs = self.ask_mgr.inbox_post(id, mid, text, update)?;
                Ok(json!({ "messages": msgs }))
            }
            "inbox_list" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                Ok(json!({ "messages": self.ask_mgr.inbox_list(id) }))
            }
            "inbox_withdraw" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or("missing session id")?;
                let mid = args
                    .get("mid")
                    .and_then(|v| v.as_str())
                    .ok_or("missing mid")?;
                let withdrawn = self.ask_mgr.inbox_withdraw(id, mid)?;
                Ok(json!({ "withdrawn": withdrawn, "alreadyTaken": !withdrawn }))
            }
            "relays_list" => {
                let sid = args.get("sid").and_then(|v| v.as_str());
                Ok(json!(self.ask_mgr.relays_list(sid)))
            }
            "relay_dismiss" => {
                let relay = args
                    .get("relay")
                    .and_then(|v| v.as_str())
                    .ok_or("missing relay id")?;
                self.ask_mgr.relay_dismiss(relay)?;
                Ok(json!({ "ok": true }))
            }
            "relay_lineage" => Ok(self.ask_mgr.relay_lineage()),
            "relay_resume" => {
                let relay = args
                    .get("relay")
                    .and_then(|v| v.as_str())
                    .ok_or("missing relay id")?;
                let cwd = args
                    .get("cwd")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty() && Path::new(s).is_dir())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.workspace.clone());
                self.ask_mgr.relay_resume(&self.engine_info.path, relay, &cwd)
            }
            "context_policy" => {
                if let Some(pol) = args.get("policy") {
                    if let Ok(mut g) = self.inner.lock() {
                        g.context_policy = pol.clone();
                    }
                }
                Ok(json!({ "ok": true }))
            }
            "context_usage" => {
                let ids: Vec<String> = args
                    .get("ids")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                let (conv_map, policy_val) = {
                    let g = self.inner.lock().map_err(|_| "lock poisoned")?;
                    (g.session_conv_ids.clone(), g.context_policy.clone())
                };
                let mut result = serde_json::Map::new();
                let mut newly_red: Vec<String> = Vec::new();
                let mut cleared_red: Vec<String> = Vec::new();
                for sid in &ids {
                    let cid = conv_map.get(sid).map(|s| s.as_str());
                    let info = crate::quota::compute_session_context(
                        sid,
                        cid,
                        None,
                        if policy_val.is_null() { None } else { Some(&policy_val) },
                    );
                    if info.level == "red" {
                        newly_red.push(sid.clone());
                    } else {
                        cleared_red.push(sid.clone());
                    }
                    result.insert(sid.clone(), serde_json::to_value(info).unwrap_or(json!({})));
                }
                if let Ok(mut g) = self.inner.lock() {
                    for s in newly_red {
                        g.red_sessions.insert(s);
                    }
                    for s in cleared_red {
                        g.red_sessions.remove(&s);
                    }
                }
                Ok(Value::Object(result))
            }
            "auth_quota" => {
                let refresh = args.get("refresh").and_then(|v| v.as_bool()).unwrap_or(false);
                Ok(self.refresh_quota_and_record(refresh))
            }
            "accounts_list" => {
                let (status, conflict) = crate::accounts::reconcile_accounts_guarded(&self.sh_home);
                if let Some(c) = conflict {
                    self.emit_event(json!({ "kind": "accounts-conflict", "conflict": c }));
                }
                Ok(status)
            }
            "account_resolve_conflict" => {
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .ok_or("missing action")?;
                let external_id = args.get("externalId").and_then(|v| v.as_str());
                let status = crate::accounts::resolve_account_conflict_with(
                    &self.sh_home,
                    crate::accounts::AGY_CRED_TARGET,
                    action,
                    external_id,
                )?;
                self.acp_pool.end_all_idle();
                crate::quota::invalidate_quota_cache(Some(&self.engine_info.path));
                let quota = self.refresh_quota_and_record(true);
                let mcache =
                    get_or_refresh_models(&self.sh_home, &self.config, self.engine.as_ref(), true);
                self.emit_event(json!({
                    "kind": "models",
                    "models": mcache.models,
                    "efforts": mcache.efforts,
                    "at": mcache.at,
                    "source": mcache.source
                }));
                self.emit_event(json!({
                    "kind": "accounts-changed",
                    "status": status.clone(),
                    "quota": quota.clone()
                }));
                Ok(json!({ "status": status, "quota": quota }))
            }
            "account_save_current" => {
                let label = args.get("label").and_then(|v| v.as_str());
                let status = crate::accounts::save_current_account_with(
                    &self.sh_home,
                    crate::accounts::AGY_CRED_TARGET,
                    label,
                )?;
                self.emit_event(json!({ "kind": "accounts-changed", "status": status.clone() }));
                Ok(status)
            }
            "account_switch" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                let _ = crate::accounts::switch_account_with(
                    &self.sh_home,
                    crate::accounts::AGY_CRED_TARGET,
                    id,
                    self.has_running_turns(),
                )?;
                self.acp_pool.end_all_idle();
                let external_agy_pids = find_external_agy_pids(&self.acp_pool.active_pids());
                crate::quota::invalidate_quota_cache(Some(&self.engine_info.path));
                let quota = self.refresh_quota_and_record(true);
                let status = crate::accounts::reconcile_accounts(&self.sh_home);
                let mcache =
                    get_or_refresh_models(&self.sh_home, &self.config, self.engine.as_ref(), true);
                self.emit_event(json!({
                    "kind": "models",
                    "models": mcache.models,
                    "efforts": mcache.efforts,
                    "at": mcache.at,
                    "source": mcache.source
                }));
                self.emit_event(json!({
                    "kind": "accounts-changed",
                    "status": status.clone(),
                    "quota": quota.clone(),
                    "externalAgyPids": external_agy_pids.clone()
                }));
                Ok(json!({ "status": status, "quota": quota, "externalAgyPids": external_agy_pids }))
            }
            "account_rename" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                let label = args.get("label").and_then(|v| v.as_str()).ok_or("missing label")?;
                let status = crate::accounts::rename_account_with(
                    &self.sh_home,
                    crate::accounts::AGY_CRED_TARGET,
                    id,
                    label,
                )?;
                self.emit_event(json!({ "kind": "accounts-changed", "status": status.clone() }));
                Ok(status)
            }
            "account_remove" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                let sign_out = args
                    .get("signOutIfActive")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let (status, signed_out) = crate::accounts::remove_account_with(
                    &self.sh_home,
                    crate::accounts::AGY_CRED_TARGET,
                    id,
                    self.has_running_turns(),
                    sign_out,
                )?;
                if signed_out {
                    self.acp_pool.end_all_idle();
                    crate::quota::invalidate_quota_cache(Some(&self.engine_info.path));
                }
                self.emit_event(json!({
                    "kind": "accounts-changed",
                    "status": status.clone(),
                    "signedOut": signed_out
                }));
                Ok(status)
            }
            "account_signout" => {
                let status = crate::accounts::sign_out_with(
                    &self.sh_home,
                    crate::accounts::AGY_CRED_TARGET,
                    self.has_running_turns(),
                )?;
                self.acp_pool.end_all_idle();
                crate::quota::invalidate_quota_cache(Some(&self.engine_info.path));
                self.emit_event(json!({
                    "kind": "accounts-changed",
                    "status": status.clone(),
                    "signedOut": true
                }));
                Ok(status)
            }
            "account_add_login" | "agy_login" => {
                let label = args
                    .get("label")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                self.start_account_login(label)
            }
            "notify_show" => {
                let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("app");
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("Omega Agent");
                let body = args.get("body").and_then(|v| v.as_str()).unwrap_or("");
                let tag = args.get("tag").and_then(|v| v.as_str());
                let group = args.get("group").and_then(|v| v.as_str());
                crate::notify::show_toast(&self.sh_home, key, title, body, tag, group)
            }
            "setup_banner_get" => {
                let p = self.sh_home.join("setup-banner.json");
                let v = fs::read_to_string(&p)
                    .ok()
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                    .unwrap_or_else(|| json!({ "dismissedVersion": null }));
                Ok(v)
            }
            "setup_banner_dismiss" => {
                let ver = args
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or(env!("CARGO_PKG_VERSION"));
                let p = self.sh_home.join("setup-banner.json");
                atomic_write_json(&p, &json!({ "dismissedVersion": ver }))?;
                Ok(json!({ "dismissedVersion": ver }))
            }
            // ---- Right Pane Viewers, Artifacts & Downloads (M5: FVW-*, RPN-*, LNK-*) ----
            "preview_file" => {
                let path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or("missing path")?;
                let cwd = args.get("cwd").and_then(|v| v.as_str());
                let sid = args.get("sessionId").and_then(|v| v.as_str());
                let mapped_cid = sid.and_then(|s| {
                    self.inner
                        .lock()
                        .ok()
                        .and_then(|g| g.session_conv_ids.get(s).cloned())
                });
                let conv_id = mapped_cid.as_deref().or(sid);
                Ok(crate::preview::preview_file_in_context(path, cwd, conv_id))
            }
            "list_folder" => {
                let path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or("missing path")?;
                let show_hidden = args
                    .get("showHidden")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                Ok(crate::preview::list_folder(path, show_hidden))
            }
            "list_brain_artifacts" => {
                let cid = args.get("id").and_then(|v| v.as_str()).unwrap_or("");
                Ok(json!(crate::preview::list_brain_artifacts(cid)))
            }
            "repo_summary" => {
                let path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or("missing path")?;
                Ok(crate::preview::repo_summary(path))
            }
            "download_artifact" => {
                let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("text");
                let value = args.get("value").and_then(|v| v.as_str()).unwrap_or("");
                let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("artifact");
                let to = args.get("to").and_then(|v| v.as_str()).map(PathBuf::from);
                crate::preview::download_artifact(kind, value, name, to.as_deref())
            }
            "reveal_in_explorer" => {
                let path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or("missing path")?;
                crate::preview::reveal_in_explorer(path)?;
                Ok(json!({ "ok": true }))
            }
            "open_external" => {
                let target = args
                    .get("target")
                    .and_then(|v| v.as_str())
                    .ok_or("missing target")?;
                crate::preview::open_external(target)?;
                Ok(json!({ "ok": true }))
            }
            "models_list" => {
                let cache =
                    get_or_refresh_models(&self.sh_home, &self.config, self.engine.as_ref(), false);
                Ok(models_to_json(&cache))
            }
            "models_refresh" => {
                let cache =
                    get_or_refresh_models(&self.sh_home, &self.config, self.engine.as_ref(), true);
                let val = models_to_json(&cache);
                self.emit_event(json!({
                    "kind": "models",
                    "models": cache.models,
                    "efforts": cache.efforts,
                    "at": cache.at,
                    "source": cache.source
                }));
                Ok(val)
            }
            "work_types_list" => {
                let mut list = self.connectors.list_summaries();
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
                    "enabled": true,
                    "trusted": true,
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
                    "enabled": true,
                    "trusted": true,
                    "health": { "state": "ok", "at": now_epoch_ms() }
                }));
                Ok(Value::Array(list))
            }
            "work_type_save" => {
                let def_val = args.get("def").cloned().ok_or("missing def")?;
                let approve = args.get("approve").and_then(|v| v.as_bool()).unwrap_or(false);
                let def: WorkTypeDef =
                    serde_json::from_value(def_val).map_err(|e| format!("Invalid work type: {e}"))?;
                let saved = self.connectors.save_def(def, approve)?;
                Ok(serde_json::to_value(saved).unwrap_or(json!({ "ok": true })))
            }
            "work_type_remove" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                let removed = self.connectors.remove_def_with_undo(id)?;
                Ok(json!({ "removed": removed }))
            }
            "work_type_undo_remove" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                let restored = self.connectors.undo_remove_def(id)?;
                Ok(json!({ "restored": restored }))
            }
            "work_type_call" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                let verb = args.get("verb").and_then(|v| v.as_str()).unwrap_or("list");
                let params = args.get("params").cloned().unwrap_or_else(|| json!({}));
                let refresh = args.get("refresh").and_then(|v| v.as_bool()).unwrap_or(false);
                let defs = self.connectors.list_defs();
                let def = defs
                    .into_iter()
                    .find(|d| d.id == id)
                    .ok_or_else(|| format!("Unknown work type '{id}'."))?;
                let live_res = if def.source == "cli" {
                    let r = if verb == "list" && def.kind == "list" {
                        self.connectors.list_cli_paginated(&def, refresh)
                    } else {
                        self.connectors.invoke_cli(&def, verb, &params, refresh)
                    };
                    // Write successful CLI email/messages results to DPAPI work cache (WC-01..05)
                    if r.get("ok").and_then(|v| v.as_bool()).unwrap_or(false)
                        && (def.kind == "email" || def.kind == "messages")
                    {
                        let cdays = if def.cache_days == 0 { 30 } else { def.cache_days };
                        let cmax = if def.cache_max_mb == 0 { 200 } else { def.cache_max_mb };
                        if verb == "list" || verb == "conversations" {
                            let _ = crate::workcache::write_entry(
                                &self.sh_home,
                                &def.id,
                                "__list__",
                                &def.kind,
                                def.kind == "messages",
                                &r,
                                cdays,
                                cmax,
                                None,
                            );
                        } else if verb == "get" {
                            if let Some(mid) = params.get("id").and_then(|v| v.as_str()) {
                                let payload = r.get("item").or_else(|| r.get("data")).unwrap_or(&r);
                                let _ = crate::workcache::write_entry(
                                    &self.sh_home,
                                    &def.id,
                                    mid,
                                    &def.kind,
                                    false,
                                    payload,
                                    cdays,
                                    cmax,
                                    None,
                                );
                            }
                        } else if verb == "messages" {
                            if let Some(cid) = params.get("convId").and_then(|v| v.as_str()) {
                                let _ = crate::workcache::write_entry(
                                    &self.sh_home,
                                    &def.id,
                                    cid,
                                    &def.kind,
                                    true,
                                    &r,
                                    cdays,
                                    cmax,
                                    None,
                                );
                            }
                        }
                    }
                    r
                } else {
                    crate::webconn::call_web_verb(&self.sh_home, &def, verb, &params)
                };

                // WC-03 / WC-05 / WC-10: Offline fallback to DPAPI work cache on non-not_found failure
                let is_ok = live_res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let err_code = live_res
                    .get("error")
                    .and_then(|e| e.get("code"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !is_ok && err_code != "not_found" && (def.kind == "email" || def.kind == "messages") {
                    let cache_key = match verb {
                        "list" | "conversations" => Some(("__list__", def.kind == "messages")),
                        "get" => params.get("id").and_then(|v| v.as_str()).map(|s| (s, false)),
                        "messages" => params.get("convId").and_then(|v| v.as_str()).map(|s| (s, true)),
                        _ => None,
                    };
                    if let Some((ck, is_conv)) = cache_key {
                        if let Some(env) = crate::workcache::read_entry(&self.sh_home, &def.id, ck, is_conv, true, None) {
                            let mut out = json!({
                                "ok": true,
                                "cached": true,
                                "cachedAt": env.fetched_at,
                                "offlineError": live_res.get("error").cloned()
                            });
                            if verb == "get" {
                                out["item"] = env.payload;
                            } else if let Some(rows) = env.payload.get("rows").or_else(|| env.payload.get("messages")) {
                                out["rows"] = rows.clone();
                                if let Some(meta) = env.payload.get("meta") {
                                    out["meta"] = meta.clone();
                                }
                            } else {
                                out["item"] = env.payload;
                            }
                            return Ok(out);
                        }
                    }
                }
                Ok(live_res)
            }
            "work_cache_read" => {
                let type_id = args.get("typeId").and_then(|v| v.as_str()).ok_or("missing typeId")?;
                let item_id = args.get("itemId").and_then(|v| v.as_str()).unwrap_or("__list__");
                let is_conv = args.get("isConv").and_then(|v| v.as_bool()).unwrap_or(false);
                if let Some(env) = crate::workcache::read_entry(&self.sh_home, type_id, item_id, is_conv, true, None) {
                    Ok(json!({ "hit": true, "cachedAt": env.fetched_at, "payload": env.payload }))
                } else {
                    Ok(json!({ "hit": false }))
                }
            }
            "work_cache_clear" => {
                if let Some(tid) = args.get("typeId").and_then(|v| v.as_str()) {
                    crate::workcache::clear_type_cache(&self.sh_home, tid);
                } else {
                    crate::workcache::clear_all_caches(&self.sh_home);
                }
                Ok(crate::workcache::cache_stats(&self.sh_home))
            }
            "work_cache_stats" => Ok(crate::workcache::cache_stats(&self.sh_home)),
            "work_rows_autodetect" => {
                let doc = args.get("doc").cloned().unwrap_or(Value::Null);
                let cands: Vec<Value> = crate::webconn::auto_detect_rows_paths(&doc)
                    .into_iter()
                    .map(|(path, count, depth)| json!({ "path": path, "count": count, "depth": depth }))
                    .collect();
                Ok(Value::Array(cands))
            }
            "triage_get" => {
                let ledger = crate::triage::load_triage_ledger(&self.sh_home);
                Ok(crate::triage::triage_to_json(&ledger))
            }
            "triage_set" => {
                let type_id = args.get("typeId").and_then(|v| v.as_str()).ok_or("missing typeId")?;
                let item_id = args.get("itemId").and_then(|v| v.as_str()).ok_or("missing itemId")?;
                let state = args.get("state").and_then(|v| v.as_str());
                let ledger = crate::triage::set_triage_state(&self.sh_home, type_id, item_id, state, None)?;
                Ok(crate::triage::triage_to_json(&ledger))
            }
            "triage_prune" => {
                let active: HashSet<String> = self
                    .connectors
                    .list_defs()
                    .into_iter()
                    .map(|d| d.id)
                    .collect();
                let ledger = crate::triage::prune_triage_ledger(&self.sh_home, &active, None)?;
                Ok(crate::triage::triage_to_json(&ledger))
            }
            "work_item_resolve" => {
                // WRK-12 / CT-32: resolve `item:<typeId>/<itemId>`
                let type_id = args.get("typeId").and_then(|v| v.as_str()).ok_or("missing typeId")?;
                let item_id = args.get("itemId").and_then(|v| v.as_str()).ok_or("missing itemId")?;
                let defs = self.connectors.list_defs();
                let Some(def) = defs.into_iter().find(|d| d.id == type_id) else {
                    return Ok(json!({
                        "ok": false,
                        "code": "unknown_type",
                        "message": format!("No configured work type named '{type_id}'.")
                    }));
                };
                let is_conv = def.kind == "messages";
                if let Some(env) = crate::workcache::read_entry(&self.sh_home, &def.id, item_id, is_conv, true, None) {
                    return Ok(json!({
                        "ok": true,
                        "kind": def.kind,
                        "typeId": def.id,
                        "label": def.label,
                        "cached": true,
                        "cachedAt": env.fetched_at,
                        "item": env.payload
                    }));
                }
                let verb = if def.kind == "messages" { "messages" } else { "get" };
                let params = if def.kind == "messages" {
                    json!({ "convId": item_id })
                } else {
                    json!({ "id": item_id })
                };
                let res = if def.source == "web" {
                    crate::webconn::call_web_verb(&self.sh_home, &def, verb, &params)
                } else {
                    self.connectors.invoke_cli(&def, verb, &params, false)
                };
                if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                    Ok(json!({
                        "ok": true,
                        "kind": def.kind,
                        "typeId": def.id,
                        "label": def.label,
                        "cached": false,
                        "item": res.get("item").or_else(|| res.get("rows")).cloned().unwrap_or(res)
                    }))
                } else {
                    let code = res
                        .get("error")
                        .and_then(|e| e.get("code"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("not_found");
                    let msg = if code == "not_found" {
                        format!("This item is no longer available from {}.", def.label)
                    } else {
                        res.get("error")
                            .and_then(|e| e.get("message"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Could not open item.")
                            .to_string()
                    };
                    Ok(json!({ "ok": false, "code": code, "message": msg }))
                }
            }
            "work_notify_observe" => {
                let type_id = args.get("typeId").and_then(|v| v.as_str()).ok_or("missing typeId")?;
                let type_label = args.get("label").and_then(|v| v.as_str()).unwrap_or(type_id);
                let notify_mode = args.get("notify").and_then(|v| v.as_str()).unwrap_or("unread");
                let master_on = args.get("masterEnabled").and_then(|v| v.as_bool()).unwrap_or(true);
                let app_in_front = args.get("appInFront").and_then(|v| v.as_bool()).unwrap_or(true);
                let items: Vec<crate::triage::NotifyCandidate> = args
                    .get("items")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let dec = self
                    .notify_tracker
                    .lock()
                    .map_err(|_| "notify tracker poisoned".to_string())?
                    .observe(
                        type_id,
                        type_label,
                        notify_mode,
                        master_on,
                        app_in_front,
                        &items,
                        now_epoch_ms(),
                    );
                if dec.emit_toast {
                    let _ = crate::notify::show_toast(
                        &self.sh_home,
                        &format!("work:{type_id}"),
                        &dec.toast_title,
                        &dec.toast_body,
                        Some(type_id),
                        Some("work"),
                    );
                }
                Ok(serde_json::to_value(&dec).unwrap_or_else(|_| json!({})))
            }
            "work_notify_opened" => {
                let type_id = args.get("typeId").and_then(|v| v.as_str()).ok_or("missing typeId")?;
                if let Ok(mut g) = self.notify_tracker.lock() {
                    g.mark_opened(type_id);
                }
                Ok(json!({ "cleared": true }))
            }
            // ---- Profiles, Instructions, Skills, Custom Agents & Automations (M9) ----
            "profile_export" => {
                let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("Omega Agent Profile");
                let only_id = args.get("typeId").and_then(|v| v.as_str());
                Ok(crate::profiles::export_profile(&self.sh_home, name, only_id))
            }
            "profile_save" => {
                let path = args.get("path").and_then(|v| v.as_str()).ok_or("missing path")?;
                let text = args.get("text").and_then(|v| v.as_str()).ok_or("missing text")?;
                crate::profiles::save_profile_file(&self.sh_home, path, text)
            }
            "profile_import_preview" => {
                let raw = args.get("text").and_then(|v| v.as_str()).ok_or("missing text")?;
                crate::profiles::preview_profile_import(&self.sh_home, raw)
            }
            "profile_import_apply" => {
                let raw = args.get("text").and_then(|v| v.as_str()).ok_or("missing text")?;
                crate::profiles::apply_profile_import(&self.sh_home, raw, &args)
            }
            "instruction_preview" => {
                let tpl = args.get("template").and_then(|v| v.as_str()).unwrap_or("");
                let mut ctx = HashMap::new();
                if let Some(m) = args.get("context").and_then(|v| v.as_object()) {
                    for (k, v) in m {
                        if let Some(s) = v.as_str() {
                            ctx.insert(k.clone(), s.to_string());
                        }
                    }
                }
                let (expanded, missing) = crate::profiles::expand_instruction_tokens(tpl, &ctx);
                Ok(json!({ "expanded": expanded, "missing": missing }))
            }
            "engine_rules_text" => Ok(json!({
                "askBridge": crate::profiles::RULE_ASK_BRIDGE,
                "askReadOnly": crate::profiles::RULE_ASK_READONLY,
                "askUnattended": crate::profiles::RULE_ASK_UNATTENDED,
                "networkRecovery": crate::profiles::RULE_NETWORK_RECOVERY,
                "itemCitations": crate::profiles::RULE_ITEM_CITATIONS
            })),
            "skills_list" => {
                let root = crate::skills::gemini_skills_dir();
                Ok(Value::Array(crate::skills::list_skills(&root, Some(&self.workspace))))
            }
            "skills_uninstall" => {
                let name = args.get("name").and_then(|v| v.as_str()).ok_or("missing name")?;
                let root = crate::skills::gemini_skills_dir();
                let bak = crate::skills::gemini_skills_backup_dir();
                crate::skills::uninstall_skill(&root, &bak, name)
            }
            "skills_backups" => {
                let bak = crate::skills::gemini_skills_backup_dir();
                Ok(Value::Array(crate::skills::list_skill_backups(&bak)))
            }
            "skills_restore" => {
                let name = args.get("name").and_then(|v| v.as_str()).ok_or("missing name")?;
                let path = args.get("path").and_then(|v| v.as_str()).ok_or("missing path")?;
                let root = crate::skills::gemini_skills_dir();
                crate::skills::restore_skill_backup(&root, Path::new(path), name)
            }
            "skills_source_inspect" => {
                let path = args.get("path").and_then(|v| v.as_str()).ok_or("missing path")?;
                Ok(Value::Array(crate::skills::inspect_skill_source(Path::new(path))?))
            }
            "skills_source_install" => {
                let path = args.get("path").and_then(|v| v.as_str()).ok_or("missing path")?;
                let replace = args.get("replace").and_then(|v| v.as_bool()).unwrap_or(false);
                let root = crate::skills::gemini_skills_dir();
                let bak = crate::skills::gemini_skills_backup_dir();
                crate::skills::install_skill_from_folder(&root, &bak, Path::new(path), replace)
            }
            "custom_agents_list" => Ok(Value::Array(crate::skills::list_custom_agents(&self.workspace))),
            "automations_list" => Ok(crate::automations::automations_to_json(
                &crate::automations::list_automations(&self.workspace),
            )),
            "automation_save" => {
                let raw = args.get("item").cloned().ok_or("missing item")?;
                let def: crate::automations::AutomationDef =
                    serde_json::from_value(raw).map_err(|e| format!("Invalid automation: {e}"))?;
                let list = crate::automations::upsert_automation(&self.workspace, def)?;
                Ok(crate::automations::automations_to_json(&list))
            }
            "automation_delete" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                let list = crate::automations::delete_automation(&self.workspace, id)?;
                Ok(crate::automations::automations_to_json(&list))
            }
            "automations_pause_all" => {
                let paused = args.get("paused").and_then(|v| v.as_bool()).unwrap_or(true);
                let list = crate::automations::set_all_paused(&self.workspace, paused)?;
                Ok(crate::automations::automations_to_json(&list))
            }
            "automation_record_run" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                let status = args.get("status").and_then(|v| v.as_str()).unwrap_or("ok");
                let summary = args.get("summary").and_then(|v| v.as_str()).unwrap_or("");
                let sid = args.get("sessionId").and_then(|v| v.as_str()).unwrap_or("");
                let list = crate::automations::record_run(&self.workspace, id, status, summary, sid)?;
                Ok(crate::automations::automations_to_json(&list))
            }
            // ---- Doctor, Accounts, Updates, Backup/Restore & Setup Installer (M10) ----
            "doctor_run" => {
                let probe_acp = args.get("probeAcp").and_then(|v| v.as_bool()).unwrap_or(true);
                Ok(crate::doctor::run_doctor(
                    &self.engine_info,
                    Some(&self.connectors),
                    probe_acp,
                ))
            }
            "update_check" => {
                let url = self
                    .config
                    .get("updateUrl")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                Ok(crate::doctor::check_for_updates(url, env!("CARGO_PKG_VERSION")))
            }
            "state_backup" => {
                let path = args.get("path").and_then(|v| v.as_str()).map(PathBuf::from);
                let include_wc = args
                    .get("includeWorkCaches")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                crate::backup::state_backup(&self.sh_home, path.as_deref(), include_wc)
            }
            "state_restore" => {
                let path = args.get("path").and_then(|v| v.as_str()).ok_or("missing path")?;
                crate::backup::state_restore(&self.sh_home, Path::new(path))
            }
            "installer_info" => Ok(json!({
                "defaultDest": crate::installer::default_install_dest().to_string_lossy().to_string(),
                "version": env!("CARGO_PKG_VERSION"),
                "currentExe": std::env::current_exe().ok().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
            })),
            "installer_run" => {
                let dest = args
                    .get("dest")
                    .and_then(|v| v.as_str())
                    .map(PathBuf::from)
                    .unwrap_or_else(crate::installer::default_install_dest);
                let src = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                    .unwrap_or_else(|| PathBuf::from("."));
                let add_path = args.get("addPath").and_then(|v| v.as_bool()).unwrap_or(true);
                let start_menu = args.get("startMenu").and_then(|v| v.as_bool()).unwrap_or(true);
                let desktop = args.get("desktop").and_then(|v| v.as_bool()).unwrap_or(false);
                Ok(crate::installer::run_install(&crate::installer::InstallOptions {
                    src_dir: src,
                    dest_dir: dest,
                    add_path,
                    start_menu,
                    desktop,
                }))
            }
            "work_secret_set" => {
                let type_id = args.get("typeId").and_then(|v| v.as_str()).ok_or("missing typeId")?;
                let name = args.get("name").and_then(|v| v.as_str()).ok_or("missing name")?;
                let value = args.get("value").and_then(|v| v.as_str()).ok_or("missing value")?;
                let fp = crate::secrets::write_secret(type_id, name, value)?;
                Ok(json!({ "set": true, "fingerprint": fp }))
            }
            "work_secret_delete" => {
                let type_id = args.get("typeId").and_then(|v| v.as_str()).ok_or("missing typeId")?;
                let name = args.get("name").and_then(|v| v.as_str()).ok_or("missing name")?;
                crate::secrets::delete_secret(type_id, name);
                Ok(json!({ "deleted": true }))
            }
            "work_git_repos" => {
                let roots: Vec<String> = self
                    .config
                    .get("repoRoots")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(json!(crate::work::list_git_repos(&self.workspace, &roots)))
            }
            "my_items_list" => Ok(crate::work::my_items_to_json(&crate::work::list_my_items(
                &self.sh_home,
            ))),
            "my_item_add" => {
                let raw = args.get("item").cloned().ok_or("missing item")?;
                let mut item: crate::work::MyItem =
                    serde_json::from_value(raw).map_err(|e| format!("Invalid item: {e}"))?;
                if item.id.is_empty() {
                    item.id = format!("mi-{}", now_epoch_ms());
                }
                if item.added_at == 0 {
                    item.added_at = now_epoch_ms();
                }
                let all = crate::work::add_my_item(&self.sh_home, item)?;
                Ok(crate::work::my_items_to_json(&all))
            }
            "my_item_remove" => {
                let id = args.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
                let all = crate::work::remove_my_item(&self.sh_home, id)?;
                Ok(crate::work::my_items_to_json(&all))
            }
            "work_item_snapshot" => {
                let type_id = args.get("typeId").and_then(|v| v.as_str()).ok_or("missing typeId")?;
                let item_id = args.get("itemId").and_then(|v| v.as_str()).ok_or("missing itemId")?;
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or(item_id);
                let payload = args.get("item").cloned().unwrap_or_else(|| json!({}));
                let folder = ensure_item_folder(&self.workspace, type_id, item_id, title)?;
                let item_file = folder.join("item.json");
                atomic_write_json(&item_file, &payload)?;
                Ok(json!({
                    "folder": folder.to_string_lossy().to_string(),
                    "itemFile": item_file.to_string_lossy().to_string()
                }))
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

/// Enumerate running `agy.exe` PIDs not managed by Omega's warm ACP pool.
fn find_external_agy_pids(managed_pids: &[u32]) -> Vec<u32> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let Ok(out) = std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq agy.exe", "/FO", "CSV", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut pids = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if !trimmed.starts_with('"') {
                continue;
            }
            let mut parts = trimmed.split(',');
            let _name = parts.next();
            if let Some(pid_col) = parts.next() {
                if let Ok(pid) = pid_col.trim_matches('"').trim().parse::<u32>() {
                    if !managed_pids.contains(&pid) {
                        pids.push(pid);
                    }
                }
            }
        }
        pids
    }
    #[cfg(unix)]
    {
        let Ok(out) = std::process::Command::new("ps")
            .args(["-axo", "pid=,comm="])
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let my_pid = std::process::id();
        let text = String::from_utf8_lossy(&out.stdout);
        let mut pids = Vec::new();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let Some(pid_s) = parts.next() else { continue };
            let Some(comm) = parts.next() else { continue };
            let base = comm.rsplit('/').next().unwrap_or(comm);
            if base == "agy" {
                if let Ok(pid) = pid_s.parse::<u32>() {
                    if pid != my_pid && !managed_pids.contains(&pid) {
                        pids.push(pid);
                    }
                }
            }
        }
        pids
    }
    #[cfg(all(not(windows), not(unix)))]
    {
        let _ = managed_pids;
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;

    fn make_core(tag: &str) -> (Arc<Core>, PathBuf) {
        let root = std::env::temp_dir().join(format!("sh-core-{tag}-{}", Uuid::new_v4()));
        let sh_home = root.join("home");
        let ws = root.join("ws");
        fs::create_dir_all(&sh_home).unwrap();
        fs::create_dir_all(&ws).unwrap();
        let emit: EmitFn = Arc::new(|_| {});
        let core = Arc::new(Core::new(sh_home, ws, default_config(), emit));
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
        let asks = ws.join(".omega").join("asks");
        fs::create_dir_all(&asks).unwrap();
        fs::write(asks.join("closed"), b"1").unwrap();

        let core = Arc::new(Core::new(
            sh_home.clone(),
            ws.clone(),
            default_config(),
            Arc::new(|_| {}),
        ));
        assert!(sh_home.join("turns").is_dir());
        assert!(sh_home.join("attachments").is_dir());
        assert!(sh_home.join("cache").join("work").is_dir());
        assert!(sh_home.join("shell").is_dir());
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

    #[test]
    fn que_01_optimistic_queue_versioning_and_clear() {
        let (core, root) = make_core("queue");
        let q0 = core.dispatch("get_queue", json!({ "id": "s1" })).unwrap();
        assert_eq!(q0["version"], 0);

        let item = json!([{
            "prompt": "first",
            "policy": "allow-all",
            "model": "auto",
            "cwd": root.to_string_lossy(),
            "name": "",
            "is_new": false,
            "engine": true,
            "now": false,
            "ask": "on",
            "askTimeout": 1800,
            "acp": false,
            "agent": "",
            "effort": "",
            "context": "long"
        }]);
        let q1 = core
            .dispatch("set_queue", json!({ "id": "s1", "version": 0, "items": item }))
            .unwrap();
        assert_eq!(q1["version"], 1);
        assert_eq!(q1["items"].as_array().unwrap().len(), 1);

        // Stale version fails optimistically
        let stale = core.dispatch("set_queue", json!({ "id": "s1", "version": 0, "items": [] }));
        assert!(stale.is_err());

        let cleared = core.dispatch("clear_queue", json!({ "id": "s1" })).unwrap();
        assert_eq!(cleared["items"].as_array().unwrap().len(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cnv_12_shell_blocks_persist_and_truncate_at_64kb() {
        let (core, root) = make_core("shellblk");
        let huge = "x".repeat(70_000);
        core.dispatch(
            "shell_blocks_save",
            json!({ "id": "sess-12345", "blocks": [{ "cmd": "dir", "output": huge }] }),
        )
        .unwrap();
        let loaded = core
            .dispatch("shell_blocks_get", json!({ "id": "sess-12345" }))
            .unwrap();
        let arr = loaded.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["output"].as_str().unwrap().len(), 65_536);
        assert_eq!(arr[0]["truncated"], true);
        let _ = fs::remove_dir_all(&root);
    }
}
