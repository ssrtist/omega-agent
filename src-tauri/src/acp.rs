//! Warm `agy acp --stdio` JSON-RPC 2.0 engine, warm pool & orphan sweep (`03 §4.4`, `ENG-02`, `ENG-04..12`).

use crate::ask::AskManager;
use crate::permask::PermBroker;
use crate::sessions;
use crate::shellperm::{self, Decision, ShellRules};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const ACP_QUIET_MS: u64 = 20_000;
const EXIT_GRACE: Duration = Duration::from_secs(3);
const INIT_TIMEOUT: Duration = Duration::from_secs(90);
const LOAD_TIMEOUT: Duration = Duration::from_secs(300);
const CONFIG_TIMEOUT: Duration = Duration::from_secs(60);
const PARTIAL_TAIL_CHARS: usize = 12_000;

pub type EmitFn = Arc<dyn Fn(Value) + Send + Sync + 'static>;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn gen_nonce() -> String {
    format!("{:x}-{}", now_ms(), std::process::id())
}

#[derive(Debug, Clone)]
pub struct AcpTurnParams {
    pub sid: String,
    pub conversation_id: Option<String>,
    pub prompt: String,
    pub cwd: PathBuf,
    pub policy: String,
    pub policy_flags: Vec<String>,
    pub model: String,
    pub effort: String,
    pub agent: String,
    pub ask_mode: String,
    pub ask_timeout_s: u64,
    pub unattended: bool,
    pub engine_rule: bool,
    pub standing_hash: String,
    pub system_prompt_append: Option<String>,
}

impl AcpTurnParams {
    pub fn acp_key(&self) -> String {
        format!(
            "{}|{}|engine={}|ask={}/{}|standing={}",
            self.policy,
            self.policy_flags.join(" "),
            self.engine_rule,
            self.ask_mode,
            self.ask_timeout_s,
            self.standing_hash
        )
    }
}

#[derive(Debug, Clone)]
pub struct AcpPromptResult {
    pub conversation_id: String,
    pub stop_reason: String,
    pub usage: Option<Value>,
    pub final_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OrphanEntry {
    pid: u32,
    sid: String,
}

pub struct AcpHost {
    pub sid: String,
    pub key: String,
    pub pid: u32,
    nonce_id: String,
    cwd: PathBuf,
    conversation_id: Mutex<Option<String>>,
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Option<Child>>,
    pending: Mutex<HashMap<u64, mpsc::Sender<Value>>>,
    next_id: AtomicU64,
    prompting: AtomicBool,
    close_after: AtomicBool,
    alive: AtomicBool,
    last_used_ms: AtomicU64,
    last_update_ms: AtomicU64,
    last_transcript_len: AtomicU64,
    last_transcript_mtime_ms: AtomicU64,
    open_subagents: AtomicU64,
    rules: Mutex<Option<ShellRules>>,
    unattended: AtomicBool,
    turn_text_acc: Mutex<String>,
    segment: AtomicU64,
    permask: PermBroker,
    ask_mgr: AskManager,
    emit: EmitFn,
}

impl AcpHost {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        agy_path: &str,
        sh_home: &Path,
        params: &AcpTurnParams,
        permask: PermBroker,
        ask_mgr: AskManager,
        emit: EmitFn,
    ) -> Result<Arc<Self>, String> {
        let nonce_id = format!("acp-{}", gen_nonce());
        let saved_rules = permask.saved_rules();
        let with_bridge = params.ask_mode != "off";
        let split = shellperm::acp_args(&params.policy_flags, &saved_rules, with_bridge);

        let turns_dir = sh_home.join("turns");
        let _ = fs::create_dir_all(&turns_dir);
        let err_path = turns_dir.join(format!("{nonce_id}.err.log"));
        let err_file = File::create(&err_path).map_err(|e| e.to_string())?;

        let mut cmd = Command::new(agy_path);
        cmd.args(["acp", "--stdio"]);
        if split.allow_all {
            cmd.arg("--dangerously-skip-permissions");
        } else if split.shell_denied {
            cmd.args(["--mode", "plan"]);
        }

        cmd.current_dir(&params.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(err_file))
            .env("SH_SESSION_ID", &nonce_id)
            .env("SH_ASK_DIR", ask_mgr.ask_dir())
            .env("SH_ASK_MODE", &params.ask_mode)
            .env("SH_ASK_TIMEOUT", params.ask_timeout_s.to_string())
            .env("SH_ACP_OWNER", std::process::id().to_string());

        // Prepend exe dir to PATH so `omega-ask` is directly callable (`ENG-10`)
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let cur_path = std::env::var_os("PATH").unwrap_or_default();
                let mut paths = vec![dir.to_path_buf()];
                paths.extend(std::env::split_paths(&cur_path));
                if let Ok(joined) = std::env::join_paths(paths) {
                    cmd.env("PATH", joined);
                }
            }
        }

        // NOT placed in a kill-on-close job and NEVER tree-killed (`ENG-09`)
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Could not start agy acp --stdio: {e}"))?;
        let pid = child.id();
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to open ACP stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to open ACP stdout".to_string())?;

        ask_mgr.write_acp_sid_map(&nonce_id, &params.sid);

        let rules_opt = if split.allow_all {
            None
        } else {
            Some(split.rules)
        };

        let host = Arc::new(Self {
            sid: params.sid.clone(),
            key: params.acp_key(),
            pid,
            nonce_id,
            cwd: params.cwd.clone(),
            conversation_id: Mutex::new(params.conversation_id.clone()),
            stdin: Mutex::new(Some(stdin)),
            child: Mutex::new(Some(child)),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            prompting: AtomicBool::new(false),
            close_after: AtomicBool::new(false),
            alive: AtomicBool::new(true),
            last_used_ms: AtomicU64::new(now_ms()),
            last_update_ms: AtomicU64::new(now_ms()),
            last_transcript_len: AtomicU64::new(0),
            last_transcript_mtime_ms: AtomicU64::new(0),
            open_subagents: AtomicU64::new(0),
            rules: Mutex::new(rules_opt),
            unattended: AtomicBool::new(params.unattended),
            turn_text_acc: Mutex::new(String::new()),
            segment: AtomicU64::new(0),
            permask,
            ask_mgr,
            emit,
        });

        host.spawn_reader(stdout);

        // Handshake: initialize -> session/load or session/new
        let init_res = host.rpc_call(
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {},
                "clientInfo": {
                    "name": "omega",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
            Some(INIT_TIMEOUT),
        );
        if let Err(e) = init_res {
            host.shutdown_gentle();
            return Err(format!("ACP initialize failed: {e}"));
        }

        // Load existing session or create a new one
        let load_res = if let Some(ref cid) = params.conversation_id {
            match host.rpc_call(
                "session/load",
                json!({
                    "sessionId": cid,
                    "cwd": params.cwd.to_string_lossy().to_string(),
                    "mcpServers": []
                }),
                Some(LOAD_TIMEOUT),
            ) {
                Ok(v) => Ok(v),
                Err(_) => {
                    // Empty / uncreated conversation -> fall back to session/new
                    let mut p = json!({
                        "cwd": params.cwd.to_string_lossy().to_string(),
                        "mcpServers": []
                    });
                    if let Some(ref sys_append) = params.system_prompt_append {
                        if !sys_append.trim().is_empty() {
                            p["_meta"] = json!({
                                "antigravity": {
                                    "systemPrompt": { "append": sys_append }
                                }
                            });
                        }
                    }
                    host.rpc_call("session/new", p, Some(LOAD_TIMEOUT))
                }
            }
        } else {
            let mut p = json!({
                "cwd": params.cwd.to_string_lossy().to_string(),
                "mcpServers": []
            });
            if let Some(ref sys_append) = params.system_prompt_append {
                if !sys_append.trim().is_empty() {
                    p["_meta"] = json!({
                        "antigravity": {
                            "systemPrompt": { "append": sys_append }
                        }
                    });
                }
            }
            host.rpc_call("session/new", p, Some(LOAD_TIMEOUT))
        };

        let session_reply = match load_res {
            Ok(v) => v,
            Err(e) => {
                host.shutdown_gentle();
                return Err(format!("ACP session start failed: {e}"));
            }
        };

        if let Some(new_cid) = session_reply
            .get("sessionId")
            .and_then(|v| v.as_str())
            .map(String::from)
        {
            if let Ok(mut g) = host.conversation_id.lock() {
                *g = Some(new_cid);
            }
        }

        host.record_transcript_stat();

        Ok(host)
    }

    fn spawn_reader(self: &Arc<Self>, stdout: std::process::ChildStdout) {
        let host = Arc::clone(self);
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(raw) = line else { break };
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                host.handle_incoming(msg);
            }
            host.alive.store(false, Ordering::SeqCst);
            host.prompting.store(false, Ordering::SeqCst);
            host.permask.on_host_exit(&host.sid);
            host.ask_mgr.remove_acp_sid_map(&host.nonce_id);
            if let Ok(mut pending) = host.pending.lock() {
                for (_, tx) in pending.drain() {
                    let _ = tx.send(json!({ "error": { "message": "ACP process closed" } }));
                }
            }
        });
    }

    fn send_json(&self, val: &Value) -> Result<(), String> {
        let mut line = serde_json::to_string(val).map_err(|e| e.to_string())?;
        line.push('\n');
        let mut g = self.stdin.lock().map_err(|_| "stdin lock poisoned")?;
        let stdin = g
            .as_mut()
            .ok_or_else(|| "ACP stdin is closed".to_string())?;
        stdin
            .write_all(line.as_bytes())
            .map_err(|e| format!("ACP write failed: {e}"))?;
        stdin.flush().map_err(|e| format!("ACP flush failed: {e}"))?;
        Ok(())
    }

    fn rpc_call(
        &self,
        method: &str,
        params: Value,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        {
            let mut p = self.pending.lock().map_err(|_| "pending lock poisoned")?;
            p.insert(id, tx);
        }
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        if let Err(e) = self.send_json(&req) {
            if let Ok(mut p) = self.pending.lock() {
                p.remove(&id);
            }
            return Err(e);
        }
        let reply = match timeout {
            Some(dur) => rx
                .recv_timeout(dur)
                .map_err(|_| format!("ACP {method} timed out after {} s", dur.as_secs()))?,
            None => rx
                .recv()
                .map_err(|_| format!("ACP {method} channel closed"))?,
        };
        if let Some(err) = reply.get("error") {
            let msg = err
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("ACP error");
            return Err(msg.to_string());
        }
        Ok(reply.get("result").cloned().unwrap_or(Value::Null))
    }

    fn send_notification(&self, method: &str, params: Value) -> Result<(), String> {
        self.send_json(&json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        }))
    }

    fn handle_incoming(self: &Arc<Self>, msg: Value) {
        let has_id = msg.get("id").is_some();
        let method = msg.get("method").and_then(|v| v.as_str()).map(String::from);

        match (has_id, method) {
            // Response to our request
            (true, None) => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                    if let Ok(mut p) = self.pending.lock() {
                        if let Some(tx) = p.remove(&id) {
                            let _ = tx.send(msg);
                        }
                    }
                }
            }
            // Incoming request from agent
            (true, Some(m)) => {
                let rpc_id = msg.get("id").cloned().unwrap_or(Value::Null);
                let params = msg.get("params").cloned().unwrap_or(Value::Null);
                if m == "session/request_permission" {
                    self.handle_permission_request(rpc_id, params);
                } else {
                    // Unsupported incoming methods get -32601 (`ENG-02`)
                    let _ = self.send_json(&json!({
                        "jsonrpc": "2.0",
                        "id": rpc_id,
                        "error": {
                            "code": -32601,
                            "message": format!("Omega Agent does not support {m}")
                        }
                    }));
                }
            }
            // Notification from agent
            (false, Some(m)) => {
                if m == "session/update" {
                    self.handle_session_update(msg.get("params").cloned().unwrap_or(Value::Null));
                }
            }
            _ => {}
        }
    }

    fn handle_permission_request(self: &Arc<Self>, rpc_id: Value, params: Value) {
        let tool_call = params.get("toolCall").cloned().unwrap_or(Value::Null);
        let options = params
            .get("options")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let rules_guard = self.rules.lock().ok().and_then(|g| g.clone());

        let decision = shellperm::decide_request(rules_guard.as_ref(), &tool_call, &options, true);
        match decision {
            Decision::Allow(opt_id) => {
                let _ = self.send_json(&json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "result": {
                        "outcome": {
                            "outcome": "selected",
                            "optionId": opt_id
                        }
                    }
                }));
            }
            Decision::Reject(why) => {
                let outcome = match shellperm::find_option_id(&options, "reject_once") {
                    Some(opt) => json!({ "outcome": "selected", "optionId": opt }),
                    None => json!({ "outcome": "cancelled" }),
                };
                let _ = self.send_json(&json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "result": { "outcome": outcome }
                }));
                let cmds = shellperm::extract_commands(&tool_call);
                let label = if cmds.is_empty() {
                    tool_call
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("tool call")
                        .to_string()
                } else {
                    cmds.join(" ; ")
                };
                (self.emit)(json!({
                    "kind": "stream",
                    "id": self.sid,
                    "events": [{
                        "id": format!("perm-deny-{}", now_ms()),
                        "type": "system.notification",
                        "timestamp": chrono_iso_now(),
                        "data": { "content": format!("✕ Denied: {label} ({why})") }
                    }]
                }));
            }
            Decision::Ask { suggest, why } => {
                let host_weak = Arc::downgrade(self);
                let rpc_id_clone = rpc_id.clone();
                let req_id_str = match &rpc_id {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                self.permask.open_request(
                    self.sid.clone(),
                    req_id_str,
                    &tool_call,
                    options,
                    self.cwd.to_string_lossy().to_string(),
                    self.unattended.load(Ordering::SeqCst),
                    suggest,
                    why,
                    Box::new(move |result_val| {
                        if let Some(h) = host_weak.upgrade() {
                            let _ = h.send_json(&json!({
                                "jsonrpc": "2.0",
                                "id": rpc_id_clone,
                                "result": result_val
                            }));
                        }
                    }),
                );
            }
        }
    }

    fn handle_session_update(&self, params: Value) {
        self.last_update_ms.store(now_ms(), Ordering::SeqCst);
        let Some(upd) = params.get("update") else {
            return;
        };
        let kind = upd
            .get("sessionUpdate")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let mut events = Vec::new();
        let ts = chrono_iso_now();

        match kind {
            "agent_message_chunk" => {
                let text = upd
                    .pointer("/content/text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !text.is_empty() {
                    if let Ok(mut acc) = self.turn_text_acc.lock() {
                        acc.push_str(text);
                    }
                    let seg = self.segment.load(Ordering::SeqCst);
                    events.push(json!({
                        "id": format!("acp-delta-{seg}-{}", now_ms()),
                        "type": "assistant.message_delta",
                        "timestamp": ts,
                        "data": { "delta": text }
                    }));
                }
            }
            "agent_thought_chunk" => {
                let text = upd
                    .pointer("/content/text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !text.is_empty() {
                    events.push(json!({
                        "id": format!("acp-thought-{}", now_ms()),
                        "type": "harness.thought_delta",
                        "timestamp": ts,
                        "data": { "delta": text }
                    }));
                }
            }
            "tool_call" => {
                self.segment.fetch_add(1, Ordering::SeqCst);
                let tc_id = upd
                    .get("toolCallId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("tc")
                    .to_string();
                let title = upd
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("tool")
                    .to_string();
                let raw_in = upd
                    .get("rawInput")
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                if title.to_ascii_lowercase().contains("subagent")
                    || title.to_ascii_lowercase().contains("invoke_subagent")
                {
                    self.open_subagents.fetch_add(1, Ordering::SeqCst);
                }
                events.push(json!({
                    "id": format!("acp-tc-start-{tc_id}"),
                    "type": "tool.execution_start",
                    "timestamp": ts,
                    "data": {
                        "toolCallId": tc_id,
                        "toolName": title,
                        "arguments": raw_in
                    }
                }));
            }
            "tool_call_update" => {
                let tc_id = upd
                    .get("toolCallId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("tc")
                    .to_string();
                let status = upd.get("status").and_then(|v| v.as_str()).unwrap_or("");
                let content_str = extract_tool_update_text(upd);
                let tail = tail_chars(&content_str, PARTIAL_TAIL_CHARS);
                if matches!(status, "completed" | "failed") {
                    if self.open_subagents.load(Ordering::SeqCst) > 0
                        && upd
                            .get("title")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_ascii_lowercase().contains("subagent"))
                            .unwrap_or(false)
                    {
                        self.open_subagents.fetch_sub(1, Ordering::SeqCst);
                    }
                    events.push(json!({
                        "id": format!("acp-tc-done-{tc_id}"),
                        "type": "tool.execution_complete",
                        "timestamp": ts,
                        "data": {
                            "toolCallId": tc_id,
                            "output": tail,
                            "ok": status != "failed"
                        }
                    }));
                } else if !tail.is_empty() {
                    events.push(json!({
                        "id": format!("acp-tc-part-{tc_id}"),
                        "type": "tool.execution_partial_result",
                        "timestamp": ts,
                        "ephemeral": true,
                        "data": {
                            "toolCallId": tc_id,
                            "partialOutput": tail
                        }
                    }));
                }
            }
            "usage_update" => {
                let used = upd.get("used").and_then(|v| v.as_u64()).unwrap_or(0);
                let size = upd.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                (self.emit)(json!({
                    "kind": "usage",
                    "id": self.sid,
                    "used": used,
                    "size": size
                }));
                return;
            }
            "session_info_update" => {
                if let Some(title) = upd.get("title").and_then(|v| v.as_str()) {
                    (self.emit)(json!({
                        "kind": "session-info",
                        "id": self.sid,
                        "title": title
                    }));
                }
                return;
            }
            _ => {}
        }

        if !events.is_empty() {
            let cid = self.conversation_id.lock().ok().and_then(|g| g.clone());
            (self.emit)(json!({
                "kind": "stream",
                "id": self.sid,
                "conversationId": cid,
                "events": events
            }));
        }
    }

    pub fn run_prompt(&self, params: &AcpTurnParams) -> Result<AcpPromptResult, String> {
        let cid = self
            .conversation_id
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .ok_or_else(|| "ACP host has no active sessionId".to_string())?;

        // Update unattended flag & active saved rules
        self.unattended.store(params.unattended, Ordering::SeqCst);
        let saved = self.permask.saved_rules();
        let split = shellperm::acp_args(&params.policy_flags, &saved, params.ask_mode != "off");
        if let Ok(mut rg) = self.rules.lock() {
            *rg = if split.allow_all { None } else { Some(split.rules) };
        }

        // Apply model / thought_level config options if requested
        let (base_model, implied_effort) = crate::models::split_model_effort_id(&params.model);
        if !params.model.is_empty() && !params.model.eq_ignore_ascii_case("auto") {
            let _ = self.rpc_call(
                "session/set_config_option",
                json!({
                    "sessionId": cid,
                    "configId": "model",
                    "value": base_model
                }),
                Some(CONFIG_TIMEOUT),
            );
        }
        let eff_to_send = if !params.effort.trim().is_empty() {
            params.effort.trim()
        } else {
            implied_effort.unwrap_or("")
        };
        if !eff_to_send.is_empty() {
            let _ = self.rpc_call(
                "session/set_config_option",
                json!({
                    "sessionId": cid,
                    "configId": "thought_level",
                    "value": eff_to_send
                }),
                Some(CONFIG_TIMEOUT),
            );
        }

        if let Ok(mut acc) = self.turn_text_acc.lock() {
            acc.clear();
        }
        self.segment.store(0, Ordering::SeqCst);
        self.prompting.store(true, Ordering::SeqCst);
        self.last_used_ms.store(now_ms(), Ordering::SeqCst);

        let res = self.rpc_call(
            "session/prompt",
            json!({
                "sessionId": cid,
                "prompt": [{ "type": "text", "text": params.prompt }]
            }),
            None,
        );

        self.prompting.store(false, Ordering::SeqCst);
        self.last_used_ms.store(now_ms(), Ordering::SeqCst);
        self.record_transcript_stat();

        let final_text = self
            .turn_text_acc
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        let val = res?;
        let stop_reason = val
            .get("stopReason")
            .and_then(|v| v.as_str())
            .unwrap_or("end_turn")
            .to_string();
        let usage = val.get("usage").cloned();

        Ok(AcpPromptResult {
            conversation_id: cid,
            stop_reason,
            usage,
            final_text,
        })
    }

    /// Steer an open ACP turn by sending a second `session/prompt` (`03 §4.5`).
    pub fn steer(&self, text: &str) -> Result<Value, String> {
        let cid = self
            .conversation_id
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .ok_or_else(|| "ACP host has no active sessionId".to_string())?;
        let t0 = Instant::now();
        (self.emit)(json!({ "kind": "steer", "id": self.sid, "text": text }));
        match self.rpc_call(
            "session/prompt",
            json!({
                "sessionId": cid,
                "prompt": [{ "type": "text", "text": text }]
            }),
            Some(Duration::from_secs(30)),
        ) {
            Ok(v) => {
                let sr = v.get("stopReason").and_then(|s| s.as_str()).unwrap_or("end_turn");
                (self.emit)(json!({
                    "kind": "steer-done",
                    "id": self.sid,
                    "ms": t0.elapsed().as_millis() as u64,
                    "stopReason": sr
                }));
                Ok(v)
            }
            Err(e) => {
                (self.emit)(json!({
                    "kind": "steer-done",
                    "id": self.sid,
                    "ms": t0.elapsed().as_millis() as u64,
                    "error": e
                }));
                Err(e)
            }
        }
    }

    /// Cancel an active ACP turn (`ENG-11`): `session/cancel` notification + cancel open perms + 5s kill fallback.
    pub fn cancel(&self) {
        self.permask.cancel_for_session(&self.sid);
        if let Some(cid) = self.conversation_id.lock().ok().and_then(|g| g.clone()) {
            let _ = self.send_notification("session/cancel", json!({ "sessionId": cid }));
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.prompting.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        if self.prompting.load(Ordering::SeqCst) {
            self.kill_process_only();
        }
    }

    /// Gentle shutdown (`ENG-09`): cancel -> close stdin -> wait 3s -> kill `agy.exe` only (never tree-kill).
    pub fn shutdown_gentle(&self) {
        if self.prompting.load(Ordering::SeqCst) {
            self.cancel();
        }
        if let Ok(mut g) = self.stdin.lock() {
            *g = None; // closing stdin tells agy acp to exit cleanly
        }
        let deadline = Instant::now() + EXIT_GRACE;
        while self.alive.load(Ordering::SeqCst) && Instant::now() < deadline {
            if let Ok(mut cg) = self.child.lock() {
                if let Some(ch) = cg.as_mut() {
                    if let Ok(Some(_)) = ch.try_wait() {
                        self.alive.store(false, Ordering::SeqCst);
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(80));
        }
        self.kill_process_only();
        self.ask_mgr.remove_acp_sid_map(&self.nonce_id);
    }

    fn kill_process_only(&self) {
        if let Ok(mut cg) = self.child.lock() {
            if let Some(mut ch) = cg.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }
        self.alive.store(false, Ordering::SeqCst);
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn is_prompting(&self) -> bool {
        self.prompting.load(Ordering::SeqCst)
    }

    pub fn is_evictable(&self, now: u64) -> bool {
        if !self.is_alive() {
            return true;
        }
        if self.is_prompting() {
            return false;
        }
        if self.open_subagents.load(Ordering::SeqCst) > 0 {
            return false;
        }
        now.saturating_sub(self.last_update_ms.load(Ordering::SeqCst)) > ACP_QUIET_MS
    }

    pub fn mark_close_after(&self, v: bool) {
        self.close_after.store(v, Ordering::SeqCst);
    }

    pub fn should_close_after(&self) -> bool {
        self.close_after.load(Ordering::SeqCst)
    }

    pub fn conversation_id(&self) -> Option<String> {
        self.conversation_id.lock().ok().and_then(|g| g.clone())
    }

    /// Snapshot current `transcript.jsonl` `(len, mtime_ms)` so external writes can be detected before reusing this host (1A).
    pub fn record_transcript_stat(&self) {
        if let Some(cid) = self.conversation_id() {
            if let Some((len, mtime)) = sessions::transcript_len_and_mtime_ms(&cid) {
                self.last_transcript_len.store(len, Ordering::SeqCst);
                self.last_transcript_mtime_ms.store(mtime, Ordering::SeqCst);
            }
        }
    }

    /// Returns true if `transcript.jsonl` was modified on disk outside this host's own turns (1A).
    pub fn transcript_changed_externally(&self) -> bool {
        let Some(cid) = self.conversation_id() else {
            return false;
        };
        let Some((cur_len, cur_mtime)) = sessions::transcript_len_and_mtime_ms(&cid) else {
            return false;
        };
        let rec_len = self.last_transcript_len.load(Ordering::SeqCst);
        let rec_mtime = self.last_transcript_mtime_ms.load(Ordering::SeqCst);
        let last_used = self.last_used_ms.load(Ordering::SeqCst);
        detect_external_transcript_growth(rec_len, rec_mtime, cur_len, cur_mtime, last_used)
    }
}

/// Pure helper for Item 1A: true when disk transcript grew/changed well after our last ACP turn.
pub fn detect_external_transcript_growth(
    recorded_len: u64,
    recorded_mtime_ms: u64,
    current_len: u64,
    current_mtime_ms: u64,
    last_used_ms: u64,
) -> bool {
    // Allow 2s grace after our own turn for Antigravity to finish flushing the final JSONL line
    const FLUSH_GRACE_MS: u64 = 2_000;
    if recorded_len == 0 && recorded_mtime_ms == 0 {
        return current_len > 0 && current_mtime_ms > last_used_ms.saturating_add(FLUSH_GRACE_MS);
    }
    if current_len == recorded_len && current_mtime_ms == recorded_mtime_ms {
        return false;
    }
    let baseline = recorded_mtime_ms.max(last_used_ms);
    current_len != recorded_len && current_mtime_ms > baseline.saturating_add(FLUSH_GRACE_MS)
}

#[derive(Clone)]
pub struct AcpPool {
    sh_home: PathBuf,
    hosts: Arc<Mutex<HashMap<String, Arc<AcpHost>>>>,
    cap: Arc<Mutex<usize>>,
    permask: PermBroker,
    ask_mgr: AskManager,
    emit: EmitFn,
}

impl AcpPool {
    pub fn new(
        sh_home: PathBuf,
        initial_cap: usize,
        permask: PermBroker,
        ask_mgr: AskManager,
        emit: EmitFn,
    ) -> Self {
        sweep_orphans(&sh_home);
        Self {
            sh_home,
            hosts: Arc::new(Mutex::new(HashMap::new())),
            cap: Arc::new(Mutex::new(initial_cap.clamp(1, 64))),
            permask,
            ask_mgr,
            emit,
        }
    }

    pub fn set_cap(&self, cap: usize) -> usize {
        let clamped = cap.clamp(1, 64);
        if let Ok(mut g) = self.cap.lock() {
            *g = clamped;
        }
        clamped
    }

    pub fn cap(&self) -> usize {
        self.cap.lock().map(|g| *g).unwrap_or(8)
    }

    pub fn get(&self, sid: &str) -> Option<Arc<AcpHost>> {
        self.hosts
            .lock()
            .ok()
            .and_then(|g| g.get(sid).cloned())
            .filter(|h| h.is_alive())
    }

    /// Return an existing warm host (restarting if `acp_key` changed or transcript changed externally) or spawn a new one (`ENG-06`, `ENG-08`, `1A`).
    pub fn acquire(&self, agy_path: &str, params: &AcpTurnParams) -> Result<Arc<AcpHost>, String> {
        let key = params.acp_key();
        let existing = self.hosts.lock().ok().and_then(|g| g.get(&params.sid).cloned());
        if let Some(host) = existing {
            let ext_changed = host.transcript_changed_externally();
            if host.is_alive() && host.key == key && !ext_changed {
                host.mark_close_after(false);
                return Ok(host);
            }
            if host.is_alive() {
                let why = if ext_changed {
                    "Transcript updated externally — reloading session."
                } else {
                    "Session permissions or settings changed."
                };
                (self.emit)(json!({
                    "kind": "acp-restart",
                    "id": params.sid,
                    "why": why
                }));
            }
            self.remove_and_shutdown(&params.sid);
        }

        self.make_room(&params.sid);

        let host = AcpHost::spawn(
            agy_path,
            &self.sh_home,
            params,
            self.permask.clone(),
            self.ask_mgr.clone(),
            self.emit.clone(),
        )?;

        if let Ok(mut g) = self.hosts.lock() {
            g.insert(params.sid.clone(), Arc::clone(&host));
        }
        self.write_orphan_registry();
        Ok(host)
    }

    /// Evict the LRU idle host if pool is at capacity (`ENG-08`).
    fn make_room(&self, incoming_sid: &str) {
        let cap = self.cap();
        let now = now_ms();
        let victim = {
            let Ok(mut g) = self.hosts.lock() else {
                return;
            };
            // Drop dead hosts first
            g.retain(|_, h| h.is_alive());
            if g.len() < cap {
                return;
            }
            g.iter()
                .filter(|(sid, h)| sid.as_str() != incoming_sid && h.is_evictable(now))
                .min_by_key(|(_, h)| h.last_used_ms.load(Ordering::SeqCst))
                .map(|(sid, _)| sid.clone())
        };
        if let Some(v_sid) = victim {
            self.remove_and_shutdown(&v_sid);
        }
    }

    pub fn remove_and_shutdown(&self, sid: &str) {
        let host = self.hosts.lock().ok().and_then(|mut g| g.remove(sid));
        if let Some(h) = host {
            h.shutdown_gentle();
            self.write_orphan_registry();
        }
    }

    /// Shut down any idle warm host bound to `conversation_id` (used when an external CLI lock clears).
    pub fn recycle_by_conversation_id(&self, conversation_id: &str) {
        let matching_sids: Vec<String> = self
            .hosts
            .lock()
            .map(|g| {
                g.iter()
                    .filter(|(_, h)| {
                        !h.is_prompting()
                            && h.conversation_id().as_deref() == Some(conversation_id)
                    })
                    .map(|(sid, _)| sid.clone())
                    .collect()
            })
            .unwrap_or_default();
        for sid in matching_sids {
            self.remove_and_shutdown(&sid);
        }
    }

    /// Tab closed (`ENG-09`): end now if idle, else mark to close right after current turn.
    pub fn close_tab(&self, sid: &str) {
        let host = self.hosts.lock().ok().and_then(|g| g.get(sid).cloned());
        if let Some(h) = host {
            if h.is_prompting() {
                h.mark_close_after(true);
            } else {
                self.remove_and_shutdown(sid);
            }
        }
    }

    /// Tab reopened: cancel pending close-after.
    pub fn keep_tab(&self, sid: &str) {
        if let Some(h) = self.get(sid) {
            h.mark_close_after(false);
        }
    }

    /// Return PIDs of all currently tracked warm ACP child processes.
    pub fn active_pids(&self) -> Vec<u32> {
        self.hosts
            .lock()
            .map(|g| g.values().map(|h| h.pid).collect())
            .unwrap_or_default()
    }

    /// End all idle warm hosts (`acp_end_all`).
    pub fn end_all_idle(&self) -> usize {
        let idle_sids: Vec<String> = self
            .hosts
            .lock()
            .map(|g| {
                g.iter()
                    .filter(|(_, h)| !h.is_prompting())
                    .map(|(k, _)| k.clone())
                    .collect()
            })
            .unwrap_or_default();
        let n = idle_sids.len();
        for sid in idle_sids {
            self.remove_and_shutdown(&sid);
        }
        n
    }

    /// Shutdown every warm host on app exit (`ENG-09`).
    pub fn shutdown_all(&self) {
        let all: Vec<Arc<AcpHost>> = self
            .hosts
            .lock()
            .map(|mut g| g.drain().map(|(_, h)| h).collect())
            .unwrap_or_default();
        for h in all {
            h.shutdown_gentle();
        }
        let reg = self
            .sh_home
            .join("acp")
            .join(format!("{}.json", std::process::id()));
        let _ = fs::remove_file(&reg);
    }

    pub fn status(&self) -> Value {
        let cap = self.cap();
        let hosts: Vec<Value> = self
            .hosts
            .lock()
            .map(|g| {
                g.values()
                    .filter(|h| h.is_alive())
                    .map(|h| {
                        json!({
                            "sid": h.sid,
                            "pid": h.pid,
                            "prompting": h.is_prompting(),
                            "lastUsedMs": h.last_used_ms.load(Ordering::SeqCst),
                            "conversationId": h.conversation_id()
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let acp_turns = hosts
            .iter()
            .filter(|h| h["prompting"].as_bool().unwrap_or(false))
            .count();
        json!({
            "cap": cap,
            "hosts": hosts,
            "acpTurns": acp_turns
        })
    }

    fn write_orphan_registry(&self) {
        let dir = self.sh_home.join("acp");
        let _ = fs::create_dir_all(&dir);
        let reg = dir.join(format!("{}.json", std::process::id()));
        let entries: Vec<OrphanEntry> = self
            .hosts
            .lock()
            .map(|g| {
                g.values()
                    .filter(|h| h.is_alive())
                    .map(|h| OrphanEntry {
                        pid: h.pid,
                        sid: h.sid.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Ok(raw) = serde_json::to_string(&entries) {
            let _ = fs::write(&reg, raw);
        }
    }
}

/// Sweep warm ACP children left behind by crashed Omega Agent instances (`ENG-12`).
pub fn sweep_orphans(sh_home: &Path) -> usize {
    let dir = sh_home.join("acp");
    let Ok(rd) = fs::read_dir(&dir) else {
        return 0;
    };
    let my_pid = std::process::id();
    let mut swept = 0usize;

    for entry in rd.flatten() {
        let path = entry.path();
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(owner_pid) = stem.parse::<u32>() else {
            continue;
        };
        if owner_pid == my_pid || is_pid_alive(owner_pid) {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(list) = serde_json::from_str::<Vec<OrphanEntry>>(&raw) {
                for item in list {
                    if item.pid > 0 && is_pid_alive(item.pid) {
                        kill_single_pid(item.pid);
                        swept += 1;
                    }
                }
            }
        }
        let _ = fs::remove_file(&path);
    }
    swept
}

/// Doctor handshake (`03 §4.4`): spawns `agy acp --stdio`, sends `initialize`, closes stdin, returns version + elapsed seconds.
pub fn handshake(agy_path: &str) -> Result<Value, String> {
    let t0 = Instant::now();
    let tmp = std::env::temp_dir().join(format!(
        "harness-doctor-handshake-{}-{}",
        std::process::id(),
        now_ms()
    ));
    let _ = fs::create_dir_all(&tmp);

    let mut cmd = Command::new(agy_path);
    cmd.args(["acp", "--stdio"])
        .current_dir(&tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, _) in std::env::vars() {
        if k.starts_with("SH_") {
            cmd.env_remove(k);
        }
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn {agy_path} acp --stdio: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let stdout = child.stdout.take().ok_or("no stdout")?;

    let init = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": 1,
            "clientCapabilities": {},
            "clientInfo": { "name": "harness-doctor", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    let _ = writeln!(stdin, "{init}");
    let _ = stdin.flush();

    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let read_res = reader.read_line(&mut line);
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    let _ = fs::remove_dir_all(&tmp);

    read_res.map_err(|e| format!("Handshake read failed: {e}"))?;
    let parsed: Value =
        serde_json::from_str(line.trim()).map_err(|e| format!("Invalid handshake JSON: {e}"))?;
    let proto = parsed
        .pointer("/result/protocolVersion")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let secs = (t0.elapsed().as_millis() as f64) / 1000.0;
    Ok(json!({
        "ok": proto >= 1,
        "protocolVersion": proto,
        "seconds": secs
    }))
}

fn is_pid_alive(pid: u32) -> bool {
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
        if pid == 0 {
            return false;
        }
        let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
        rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(all(not(windows), not(unix)))]
    {
        let _ = pid;
        false
    }
}

fn kill_single_pid(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.status();
    }
    #[cfg(unix)]
    {
        if pid > 0 {
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
                libc::kill(pid as libc::pid_t, libc::SIGKILL);
            }
        }
    }
    #[cfg(all(not(windows), not(unix)))]
    {
        let _ = pid;
    }
}

#[allow(dead_code)]
fn strip_effort_suffix(model: &str) -> &str {
    for suf in ["-low", "-medium", "-high", "-xhigh", "-max"] {
        if let Some(base) = model.strip_suffix(suf) {
            if !base.is_empty() {
                return base;
            }
        }
    }
    model
}

fn extract_tool_update_text(upd: &Value) -> String {
    if let Some(arr) = upd.get("content").and_then(|v| v.as_array()) {
        let mut parts = Vec::new();
        for item in arr {
            if let Some(t) = item.pointer("/content/text").and_then(|v| v.as_str()) {
                parts.push(t);
            } else if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                parts.push(t);
            }
        }
        return parts.join("\n");
    }
    if let Some(t) = upd.pointer("/content/text").and_then(|v| v.as_str()) {
        return t.to_string();
    }
    if let Some(t) = upd.get("rawOutput").and_then(|v| v.as_str()) {
        return t.to_string();
    }
    String::new()
}

fn tail_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        s.chars().skip(count - max_chars).collect()
    }
}

fn chrono_iso_now() -> String {
    let ms = now_ms();
    let secs = ms / 1000;
    format!("{secs}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eng_06_12_acp_key_and_orphan_sweep() {
        let p1 = AcpTurnParams {
            sid: "s1".into(),
            conversation_id: None,
            prompt: "hi".into(),
            cwd: PathBuf::from("."),
            policy: "scoped".into(),
            policy_flags: vec!["--allow-tool=write".into()],
            model: "gemini-4-hydrogen-low".into(),
            effort: "low".into(),
            agent: String::new(),
            ask_mode: "on".into(),
            ask_timeout_s: 1800,
            unattended: false,
            engine_rule: true,
            standing_hash: "abc".into(),
            system_prompt_append: None,
        };
        let mut p2 = p1.clone();
        p2.policy = "allow-all".into();
        assert_ne!(p1.acp_key(), p2.acp_key());

        let root = std::env::temp_dir().join(format!("sh-acp-orphan-{}", now_ms()));
        let acp_dir = root.join("acp");
        fs::create_dir_all(&acp_dir).unwrap();
        // Write an orphan file for a definitely-dead PID
        fs::write(acp_dir.join("999999.json"), r#"[{"pid":999998,"sid":"dead"}]"#).unwrap();
        let _ = sweep_orphans(&root);
        assert!(!acp_dir.join("999999.json").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn eng_02_tail_chars_and_strip_effort() {
        assert_eq!(strip_effort_suffix("gemini-4-hydrogen-low"), "gemini-4-hydrogen");
        assert_eq!(strip_effort_suffix("claude-opus-5-5"), "claude-opus-5-5");
        assert_eq!(tail_chars("abcdef", 3), "def");
    }

    #[test]
    fn item_1a_detects_external_transcript_growth_past_flush_grace() {
        // Unchanged -> false
        assert!(!detect_external_transcript_growth(1000, 10_000, 1000, 10_000, 10_000));
        // Grown within 2s flush grace -> false (own async flush)
        assert!(!detect_external_transcript_growth(1000, 10_000, 1200, 11_500, 10_000));
        // Grown >2s after last turn -> true (external write)
        assert!(detect_external_transcript_growth(1000, 10_000, 1500, 15_000, 10_000));
    }
}
