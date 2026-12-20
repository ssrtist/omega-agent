use crate::config::agy_home;
use crate::engine::{EngineBackend, EngineResolveInfo, ModelInfo, UsageBucket};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const MIN_AGY_VERSION: (u32, u32, u32) = (1, 5, 0);

#[derive(Debug, Clone)]
pub struct PrintTurnArgs {
    pub prompt: String,
    pub conversation_id: Option<String>,
    pub policy: String,
    pub policy_flags: Vec<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedStreamLine {
    pub conversation_id: Option<String>,
    pub events: Vec<Value>,
    pub result_usage: Option<Value>,
    pub result_status: Option<String>,
    pub result_response: Option<String>,
}

pub struct AgyBackend;

impl AgyBackend {
    pub fn new() -> Self {
        Self
    }

    /// Build exact CLI argv for `agy.exe -p --output-format stream-json`.
    pub fn build_print_args(req: &PrintTurnArgs) -> Vec<String> {
        let mut args = vec![
            "-p".to_string(),
            req.prompt.clone(),
            "--output-format".to_string(),
            "stream-json".to_string(),
            "--print-timeout".to_string(),
            "0s".to_string(),
        ];
        if let Some(cid) = req.conversation_id.as_deref().filter(|s| !s.is_empty()) {
            args.push("--conversation".to_string());
            args.push(cid.to_string());
        }
        // Policy flags (unknown policy -> read-only sandbox/plan)
        if req.policy_flags.is_empty() && req.policy == "read-only" {
            args.push("--mode".to_string());
            args.push("plan".to_string());
            args.push("--sandbox".to_string());
        } else {
            args.extend(req.policy_flags.iter().cloned());
        }
        if let Some(m) = req
            .model
            .as_deref()
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
        {
            args.push("--model".to_string());
            args.push(m.to_string());
        }
        if let Some(eff) = req.effort.as_deref().filter(|s| !s.is_empty()) {
            // Map spec "minimal" -> agy "low" if needed; agy supports none|low|medium|high|xhigh|max
            let mapped = if eff == "minimal" { "low" } else { eff };
            args.push("--effort".to_string());
            args.push(mapped.to_string());
        }
        if let Some(ag) = req.agent.as_deref().filter(|s| !s.is_empty()) {
            args.push("--agent".to_string());
            args.push(ag.to_string());
        }
        args
    }

    /// Translate one NDJSON line from `agy -p --output-format stream-json` into Omega Agent events.
    pub fn parse_stream_json_line(line: &str, seq: usize) -> Option<ParsedStreamLine> {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            return None;
        }
        let v: Value = serde_json::from_str(trimmed).ok()?;
        let event = v.get("event").and_then(|e| e.as_str()).unwrap_or("");
        let mut out = ParsedStreamLine::default();

        if let Some(cid) = v.get("conversation_id").and_then(|c| c.as_str()) {
            out.conversation_id = Some(cid.to_string());
        }

        match event {
            "init" => {
                let model = v["init"]["model"].as_str().unwrap_or("");
                let cwd = v["init"]["cwd"].as_str().unwrap_or("");
                out.events.push(json!({
                    "id": format!("agy-init-{seq}"),
                    "type": "session.start",
                    "data": { "selectedModel": model, "cwd": cwd }
                }));
            }
            "step_update" => {
                let su = &v["step_update"];
                if let Some(cid) = su.get("conversation_id").and_then(|c| c.as_str()) {
                    out.conversation_id = Some(cid.to_string());
                }
                let step_idx = su.get("step_index").and_then(|s| s.as_u64()).unwrap_or(seq as u64);
                let state = su.get("state").and_then(|s| s.as_str()).unwrap_or("");
                let step_type = su.get("step_type").and_then(|s| s.as_str()).unwrap_or("");
                let delta = su.get("text_delta").and_then(|s| s.as_str()).unwrap_or("");
                let thinking = su.get("thinking_delta").and_then(|s| s.as_str()).unwrap_or("");

                if step_type == "agent_response" {
                    if !delta.is_empty() {
                        out.events.push(json!({
                            "id": format!("agy-delta-{step_idx}-{seq}"),
                            "type": "assistant.message_delta",
                            "ephemeral": true,
                            "data": { "stepIndex": step_idx, "delta": delta }
                        }));
                    }
                    if !thinking.is_empty() {
                        out.events.push(json!({
                            "id": format!("agy-think-{step_idx}-{seq}"),
                            "type": "assistant.thought_delta",
                            "ephemeral": true,
                            "data": { "stepIndex": step_idx, "delta": thinking }
                        }));
                    }
                    if state == "DONE" {
                        if let Some(u) = su.get("usage").filter(|u| u.is_object()) {
                            out.events.push(json!({
                                "id": format!("agy-usage-{step_idx}"),
                                "type": "session.usage_checkpoint",
                                "data": normalize_usage(u)
                            }));
                        }
                    }
                } else if step_type.contains("tool") || su.get("tool_name").is_some() {
                    let tname = su
                        .get("tool_name")
                        .and_then(|s| s.as_str())
                        .unwrap_or(step_type);
                    let call_id = format!("agy-tool-{step_idx}");
                    if state == "DONE" {
                        out.events.push(json!({
                            "id": format!("agy-tc-done-{step_idx}-{seq}"),
                            "type": "tool.execution_complete",
                            "data": {
                                "toolCallId": call_id,
                                "toolName": tname,
                                "output": su.get("output").and_then(|s| s.as_str()).unwrap_or(delta),
                                "ok": su.get("error").is_none()
                            }
                        }));
                    } else {
                        out.events.push(json!({
                            "id": format!("agy-tc-start-{step_idx}"),
                            "type": "tool.execution_start",
                            "data": {
                                "toolCallId": call_id,
                                "toolName": tname,
                                "arguments": su.get("arguments").map(|a| a.to_string()).unwrap_or_default()
                            }
                        }));
                    }
                }
            }
            "result" => {
                let res = &v["result"];
                if let Some(cid) = res.get("conversation_id").and_then(|c| c.as_str()) {
                    out.conversation_id = Some(cid.to_string());
                }
                let status = res.get("status").and_then(|s| s.as_str()).unwrap_or("SUCCESS");
                let response = res.get("response").and_then(|s| s.as_str()).unwrap_or("");
                out.result_status = Some(status.to_string());
                out.result_response = Some(response.to_string());
                if let Some(u) = res.get("usage").filter(|u| u.is_object()) {
                    let norm = normalize_usage(u);
                    out.result_usage = Some(norm.clone());
                    out.events.push(json!({
                        "id": format!("agy-res-usage-{seq}"),
                        "type": "session.usage_checkpoint",
                        "data": norm
                    }));
                }
                if status == "SUCCESS" && !response.is_empty() {
                    out.events.push(json!({
                        "id": format!("agy-final-{seq}"),
                        "type": "assistant.message",
                        "data": { "content": response }
                    }));
                } else if status != "SUCCESS" {
                    let err_msg = res
                        .get("error")
                        .and_then(|e| e.as_str())
                        .unwrap_or("Turn failed");
                    out.events.push(json!({
                        "id": format!("agy-err-{seq}"),
                        "type": "session.error",
                        "data": { "message": err_msg, "status": status }
                    }));
                }
            }
            _ => {}
        }

        Some(out)
    }

    pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
        let token = raw
            .split_whitespace()
            .find(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
        let cleaned = token.trim_end_matches(|c: char| !c.is_ascii_digit());
        let mut parts = cleaned.split('.');
        let maj = parts.next()?.parse::<u32>().ok()?;
        let min = parts.next()?.parse::<u32>().ok()?;
        let pat = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        Some((maj, min, pat))
    }

    pub fn parse_models_output(stdout: &str) -> Vec<ModelInfo> {
        let mut out = Vec::new();
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((id, label)) = trimmed.split_once('\t') {
                let id = id.trim();
                let label = label.trim();
                if !id.is_empty() {
                    out.push(ModelInfo {
                        id: id.to_string(),
                        label: if label.is_empty() {
                            id.to_string()
                        } else {
                            label.to_string()
                        },
                    });
                }
            }
        }
        out
    }

    pub fn parse_usage_output(stdout: &str) -> Vec<UsageBucket> {
        let mut out = Vec::new();
        for line in stdout.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 3 {
                let pct = cols[2]
                    .trim()
                    .trim_end_matches('%')
                    .parse::<u8>()
                    .unwrap_or(0);
                let resets = cols
                    .get(3)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                out.push(UsageBucket {
                    family: cols[0].trim().to_string(),
                    window: cols[1].trim().to_string(),
                    remaining_pct: pct,
                    resets_at: resets,
                });
            }
        }
        out
    }

    fn find_on_path(bin: &str) -> Option<PathBuf> {
        #[cfg(windows)]
        let candidates: Vec<String> = if bin.to_lowercase().ends_with(".exe") {
            vec![bin.to_string()]
        } else {
            vec![format!("{bin}.exe"), bin.to_string()]
        };
        #[cfg(not(windows))]
        let candidates: Vec<String> = vec![bin.trim_end_matches(".exe").to_string()];

        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                for c in &candidates {
                    let full = dir.join(c);
                    if full.is_file() {
                        return Some(full);
                    }
                }
            }
        }
        #[cfg(not(windows))]
        {
            let home = crate::config::user_home();
            let extra_dirs = [
                home.join(".local").join("bin"),
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/usr/local/bin"),
            ];
            for dir in extra_dirs {
                for c in &candidates {
                    let full = dir.join(c);
                    if full.is_file() {
                        return Some(full);
                    }
                }
            }
        }
        None
    }

    fn run_quiet(exe: &Path, args: &[&str]) -> Result<String, String> {
        let mut cmd = Command::new(exe);
        cmd.args(args);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd
            .output()
            .map_err(|e| format!("failed to run {}: {e}", exe.display()))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("exited with {}", out.status)
            } else {
                err
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
}

impl Default for AgyBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineBackend for AgyBackend {
    fn id(&self) -> &'static str {
        "agy"
    }

    fn display_name(&self) -> &'static str {
        "Antigravity CLI"
    }

    fn binary_name(&self) -> &'static str {
        #[cfg(windows)]
        {
            "agy.exe"
        }
        #[cfg(not(windows))]
        {
            "agy"
        }
    }

    fn home_dir(&self) -> PathBuf {
        agy_home()
    }

    fn resolve(&self, configured_path: &str) -> EngineResolveInfo {
        let trimmed = configured_path.trim();
        let (exe, source) = if !trimmed.is_empty() && trimmed != "agy" && trimmed != "agy.exe" {
            (Some(PathBuf::from(trimmed)), "config".to_string())
        } else {
            (Self::find_on_path("agy"), "path".to_string())
        };

        let min_str = format!(
            "{}.{}.{}",
            MIN_AGY_VERSION.0, MIN_AGY_VERSION.1, MIN_AGY_VERSION.2
        );

        let Some(exe_path) = exe.filter(|p| p.is_file()) else {
            return EngineResolveInfo {
                name: self.display_name().to_string(),
                path: trimmed.to_string(),
                source,
                found: false,
                version: None,
                version_ok: false,
                min_version: min_str,
                error: Some(format!("{} not found on PATH", self.binary_name())),
            };
        };

        match Self::run_quiet(&exe_path, &["--version"]) {
            Ok(out) => {
                let ver_text = out.trim().to_string();
                let parsed = Self::parse_semver(&ver_text);
                let version_ok = parsed.is_some_and(|v| v >= MIN_AGY_VERSION);
                EngineResolveInfo {
                    name: self.display_name().to_string(),
                    path: exe_path.to_string_lossy().to_string(),
                    source,
                    found: true,
                    version: Some(ver_text),
                    version_ok,
                    min_version: min_str,
                    error: if version_ok {
                        None
                    } else {
                        Some("Antigravity CLI version is below minimum required".to_string())
                    },
                }
            }
            Err(e) => EngineResolveInfo {
                name: self.display_name().to_string(),
                path: exe_path.to_string_lossy().to_string(),
                source,
                found: true,
                version: None,
                version_ok: false,
                min_version: min_str,
                error: Some(e),
            },
        }
    }

    fn list_models(&self, configured_path: &str) -> Result<Vec<ModelInfo>, String> {
        let info = self.resolve(configured_path);
        if !info.found {
            return Err(info.error.unwrap_or_else(|| format!("{} not found", self.binary_name())));
        }
        let out = Self::run_quiet(Path::new(&info.path), &["models"])?;
        Ok(Self::parse_models_output(&out))
    }

    fn read_usage(&self, configured_path: &str) -> Result<Vec<UsageBucket>, String> {
        let info = self.resolve(configured_path);
        if !info.found {
            return Err(info.error.unwrap_or_else(|| format!("{} not found", self.binary_name())));
        }
        let out = Self::run_quiet(Path::new(&info.path), &["usage"])?;
        Ok(Self::parse_usage_output(&out))
    }
}

fn normalize_usage(u: &Value) -> Value {
    json!({
        "inputTokens": u.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
        "outputTokens": u.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
        "thinkingTokens": u.get("thinking_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
        "cacheReadTokens": u.get("cache_read_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
        "totalTokens": u.get("total_tokens").and_then(|v| v.as_u64()).unwrap_or(0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eng_01_builds_agy_print_args_and_parses_stream_json() {
        let argv = AgyBackend::build_print_args(&PrintTurnArgs {
            prompt: "hello".into(),
            conversation_id: Some("cid-123".into()),
            policy: "allow-all".into(),
            policy_flags: vec!["--dangerously-skip-permissions".into()],
            model: Some("gemini-4-hydrogen-low".into()),
            effort: Some("minimal".into()),
            agent: Some("research".into()),
        });
        assert!(argv.contains(&"--output-format".to_string()));
        assert!(argv.contains(&"stream-json".to_string()));
        assert!(argv.contains(&"--conversation".to_string()));
        assert!(argv.contains(&"cid-123".to_string()));
        assert!(argv.contains(&"--dangerously-skip-permissions".to_string()));
        assert!(argv.contains(&"--effort".to_string()));
        assert!(argv.contains(&"low".to_string()));
        assert!(argv.contains(&"--agent".to_string()));

        let line = r#"{"event":"result","result":{"conversation_id":"773560af","status":"SUCCESS","response":"OK\n","usage":{"input_tokens":100,"output_tokens":2,"thinking_tokens":0,"cache_read_tokens":50,"total_tokens":102}}}"#;
        let parsed = AgyBackend::parse_stream_json_line(line, 4).unwrap();
        assert_eq!(parsed.conversation_id.as_deref(), Some("773560af"));
        assert_eq!(parsed.result_status.as_deref(), Some("SUCCESS"));
        assert_eq!(parsed.events.len(), 2);
        assert_eq!(parsed.events[0]["data"]["cacheReadTokens"], 50);
        assert_eq!(parsed.events[1]["type"], "assistant.message");
    }

    #[test]
    fn prd_05_parses_agy_semver_models_and_usage() {
        assert_eq!(AgyBackend::parse_semver("1.5.27\n"), Some((1, 5, 27)));
        assert!(AgyBackend::parse_semver("1.5.27").unwrap() >= MIN_AGY_VERSION);
        assert!(AgyBackend::parse_semver("1.4.9").unwrap() < MIN_AGY_VERSION);

        let models = AgyBackend::parse_models_output(
            "gemini-4-neon-high\tGemini 4 Neon (High)\nclaude-opus-5-5-high\tClaude Opus 5.5 (High)\n",
        );
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gemini-4-neon-high");
        assert_eq!(models[1].label, "Claude Opus 5.5 (High)");

        let usage = AgyBackend::parse_usage_output(
            "Gemini Models\tWeekly Limit Remaining\t29%\t2026-12-13T03:49:06Z\nGemini Models\tFive Hour Limit Remaining\t80%\t\n",
        );
        assert_eq!(usage.len(), 2);
        assert_eq!(usage[0].remaining_pct, 29);
        assert_eq!(usage[0].resets_at.as_deref(), Some("2026-12-13T03:49:06Z"));
        assert_eq!(usage[1].remaining_pct, 80);
        assert_eq!(usage[1].resets_at, None);
    }
}
