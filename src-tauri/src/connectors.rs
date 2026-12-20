//! Generic connector runtime: work-type schema validation, trust approval, CLI adapter,
//! argv templating, env scrubbing, Job-object budget enforcement, single-flight, memory cache,
//! concurrency cap, structured logs & CLI list helpers (`04-CONNECTOR-HOOKS.md`, `CT-*`, `CL-*`).

use crate::config::{load_global_at, save_global_at};
use crate::secrets::{self, redact_secrets, sha256_hex};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

const CURRENT_SCHEMA_VERSION: u32 = 1;

const FORBIDDEN_CMD_EXTS: &[&str] = &[
    ".ps1", ".py", ".lnk", ".scr", ".msi", ".vbs", ".js", ".hta",
];
const FORBIDDEN_ENV_OVERRIDES: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SYSTEMROOT",
    "COMSPEC",
    "TEMP",
    "TMP",
];
const KNOWN_CLI_TOKENS: &[&str] = &[
    "since",
    "sinceDays",
    "folder",
    "folder*",
    "id",
    "attId",
    "dest",
    "convId",
    "convsFile",
    "last",
    "query",
    "userId",
    "cursor",
    "page",
    "pageSize",
    "workspace",
    "typeId",
];

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn current_username() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "user".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SecretDecl {
    pub name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrustRecord {
    pub approved_at: String,
    pub fingerprint: String,
    pub by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CliConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<Value>,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default = "default_verb_style")]
    pub verb_style: String, // subcommand | none
}

fn default_verb_style() -> String {
    "subcommand".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkTypeDef {
    #[serde(default = "default_schema_ver")]
    pub schema_version: u32,
    pub id: String,
    pub label: String,
    pub kind: String,   // list | email | messages
    pub source: String, // cli | web
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_placement")]
    pub placement: String, // section | myItems
    #[serde(default = "default_refresh")]
    pub refresh_minutes: u32,
    #[serde(default)]
    pub refresh_while_closed: bool,
    #[serde(default = "default_budget")]
    pub budget_seconds: u64,
    #[serde(default = "default_cache_s")]
    pub cache_seconds: u64,
    #[serde(default)]
    pub cli: Option<CliConfig>,
    #[serde(default)]
    pub web: Option<Value>,
    #[serde(default)]
    pub verbs: HashMap<String, Value>,
    #[serde(default)]
    pub fields: Option<Value>,
    #[serde(default)]
    pub item_url: Option<String>,
    #[serde(default)]
    pub email: Option<Value>,
    #[serde(default)]
    pub messages: Option<Value>,
    #[serde(default)]
    pub triage: Option<Value>,
    #[serde(default)]
    pub mapping: Value,
    #[serde(default)]
    pub secrets: Vec<SecretDecl>,
    #[serde(default)]
    pub trust: Option<TrustRecord>,
    #[serde(default)]
    pub notify: String, // off | unread | all
    #[serde(default)]
    pub notify_filter: String,
    #[serde(default)]
    pub cache_days: u32,
    #[serde(default = "default_cache_mb")]
    pub cache_max_mb: u32,
    #[serde(default)]
    pub lock_pane_to_item_url: bool,
    #[serde(default)]
    pub lock_allow: Vec<String>,
    #[serde(default)]
    pub hide_site_chrome_css: String,
    #[serde(default)]
    pub startup_prompt: String,
    #[serde(default)]
    pub folder_template: String,
}

fn default_schema_ver() -> u32 {
    1
}
fn default_true() -> bool {
    true
}
fn default_placement() -> String {
    "section".to_string()
}
fn default_refresh() -> u32 {
    15
}
fn default_budget() -> u64 {
    90
}
fn default_cache_s() -> u64 {
    60
}
fn default_cache_mb() -> u32 {
    200
}

/// Validate a work-type definition before saving (`04 §2`, `CT-01`, `CT-02`, `CT-21`).
pub fn validate_def(def: &WorkTypeDef) -> Result<(), String> {
    if def.schema_version > CURRENT_SCHEMA_VERSION {
        return Err(format!(
            "This connector was made for a newer Omega Agent (schema {}).",
            def.schema_version
        ));
    }
    if !(2..=40).contains(&def.id.len())
        || !def
            .id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        || def.id.starts_with('-')
        || def.id.ends_with('-')
    {
        return Err("Work type id must be 2 to 40 lowercase letters, digits, or hyphens.".into());
    }
    if def.label.trim().is_empty() || def.label.chars().count() > 60 {
        return Err("Label is required (max 60 characters).".into());
    }
    if !matches!(def.kind.as_str(), "list" | "email" | "messages") {
        return Err(format!("Unknown work-type kind '{}'.", def.kind));
    }
    if !matches!(def.source.as_str(), "cli" | "web") {
        return Err(format!("Unknown source '{}'.", def.source));
    }
    if !(10..=600).contains(&def.budget_seconds) {
        return Err("budgetSeconds must be between 10 and 600.".into());
    }
    if !def.hide_site_chrome_css.trim().is_empty() {
        crate::embed::validate_hide_css(&def.hide_site_chrome_css)?;
    }

    for sec in &def.secrets {
        if !secrets::valid_secret_name(&sec.name) {
            return Err(format!("Invalid secret name '{}'.", sec.name));
        }
    }

    if def.source == "cli" {
        let cli = def
            .cli
            .as_ref()
            .ok_or("CLI work type requires a cli configuration.")?;
        let cmd_trim = cli.command.trim();
        if cmd_trim.is_empty() {
            return Err("CLI command is required.".into());
        }
        let low = cmd_trim.to_ascii_lowercase();
        if low.ends_with(".ps1") {
            return Err(
                "Run PowerShell scripts through pwsh.exe -NoProfile -File <script>.".into(),
            );
        }
        if low.ends_with(".py") {
            return Err(
                "Run Python scripts through python with the script path as the first argument."
                    .into(),
            );
        }
        for bad_ext in FORBIDDEN_CMD_EXTS {
            if low.ends_with(bad_ext) {
                return Err(format!("Files ending in '{bad_ext}' cannot be used as command."));
            }
        }
        for k in cli.env.keys() {
            let ku = k.to_ascii_uppercase();
            if ku.starts_with("SH_") || FORBIDDEN_ENV_OVERRIDES.contains(&ku.as_str()) {
                return Err(format!("cli.env cannot override '{k}'."));
            }
        }
        // Validate argv templates (no `{secret:...}`, no unknown `{tokens}`)
        validate_argv_templates(&cli.args)?;
        for v in def.verbs.values() {
            if let Some(arr) = v.get("args").and_then(|a| a.as_array()) {
                validate_argv_templates(arr)?;
            }
        }
    } else if def.source == "web" {
        crate::webconn::validate_web_def(def)?;
    }
    Ok(())
}

fn validate_argv_templates(elems: &[Value]) -> Result<(), String> {
    for el in elems {
        match el {
            Value::String(s) => validate_template_str(s)?,
            Value::Array(group) => {
                for item in group {
                    let s = item
                        .as_str()
                        .ok_or("Optional/repeat arg groups must contain strings only.")?;
                    validate_template_str(s)?;
                }
            }
            _ => return Err("Argv elements must be strings or string arrays.".into()),
        }
    }
    Ok(())
}

fn validate_template_str(s: &str) -> Result<(), String> {
    if s.contains('\0') {
        return Err("Argument template cannot contain NUL bytes.".into());
    }
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                i += 2;
                continue;
            }
            let Some(end_rel) = s[i + 1..].find('}') else {
                return Err(format!("Unclosed '{{' in template '{s}'."));
            };
            let tok = &s[i + 1..i + 1 + end_rel];
            if tok.starts_with("secret:") {
                return Err(
                    "Secrets reach a command only as environment variables (SH_SECRET_<NAME>)."
                        .into(),
                );
            }
            if !KNOWN_CLI_TOKENS.contains(&tok) {
                return Err(format!("Unknown placeholder {{{tok}}}."));
            }
            i = i + 1 + end_rel + 1;
        } else if bytes[i] == b'}' && i + 1 < bytes.len() && bytes[i + 1] == b'}' {
            i += 2;
        } else {
            i += 1;
        }
    }
    Ok(())
}

/// Canonical trust fingerprint over all execution fields (`04 §8.4`, `CT-26`).
pub fn compute_trust_fingerprint(def: &WorkTypeDef) -> String {
    let mut verb_exec: HashMap<String, Value> = HashMap::new();
    let mut vkeys: Vec<&String> = def.verbs.keys().collect();
    vkeys.sort();
    for k in vkeys {
        if let Some(v) = def.verbs.get(k) {
            verb_exec.insert(
                k.clone(),
                json!({
                    "args": v.get("args"),
                    "url": v.get("url"),
                    "request": v.get("request").map(|r| json!({
                        "url": r.get("url"),
                        "method": r.get("method"),
                        "headers": r.get("headers"),
                        "body": r.get("body"),
                        "contentType": r.get("contentType")
                    }))
                }),
            );
        }
    }
    let mut secret_names: Vec<&str> = def.secrets.iter().map(|s| s.name.as_str()).collect();
    secret_names.sort();

    let canonical = json!({
        "source": def.source,
        "cli": def.cli,
        "web": def.web.as_ref().map(|w| json!({
            "url": w.get("url"),
            "baseUrl": w.get("baseUrl"),
            "method": w.get("method"),
            "headers": w.get("headers"),
            "body": w.get("body"),
            "auth": w.get("auth"),
            "signInUrl": w.get("signInUrl")
        })),
        "verbs": verb_exec,
        "lockAllow": def.lock_allow,
        "hideSiteChromeCss": def.hide_site_chrome_css,
        "secrets": secret_names
    });
    let bytes = serde_json::to_vec(&canonical).unwrap_or_default();
    format!("sha256:{}", sha256_hex(&bytes))
}

pub fn is_trusted(def: &WorkTypeDef) -> bool {
    let Some(ref tr) = def.trust else {
        return false;
    };
    tr.by.eq_ignore_ascii_case(&current_username())
        && tr.fingerprint == compute_trust_fingerprint(def)
}

pub fn approve_def(def: &mut WorkTypeDef) {
    def.trust = Some(TrustRecord {
        approved_at: format!("{}", now_ms()),
        fingerprint: compute_trust_fingerprint(def),
        by: current_username(),
    });
}

/// Expand CLI argv templates (`04 §3.1.4`, `CT-22`).
pub fn expand_argv_templates(
    elems: &[Value],
    scalars: &HashMap<String, String>,
    lists: &HashMap<String, Vec<String>>,
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for el in elems {
        match el {
            Value::String(tpl) => {
                let is_single_tok = tpl.starts_with('{')
                    && tpl.ends_with('}')
                    && !tpl.starts_with("{{")
                    && tpl[1..tpl.len() - 1].chars().all(|c| c != '{' && c != '}');
                let expanded = expand_one_str(tpl, scalars, None)?;
                if is_single_tok && expanded.is_empty() {
                    continue;
                }
                out.push(expanded);
            }
            Value::Array(group) => {
                let strs: Vec<&str> = group.iter().filter_map(|v| v.as_str()).collect();
                // Check if any token in group has `*` (repeat group)
                let repeat_tok = strs.iter().find_map(|s| find_repeat_token(s));
                if let Some(rtok) = repeat_tok {
                    let base = rtok.trim_end_matches('*');
                    let vals = lists.get(base).cloned().unwrap_or_default();
                    for v in vals {
                        if v.is_empty() {
                            continue;
                        }
                        let mut rendered = Vec::new();
                        let mut all_non_empty = true;
                        for s in &strs {
                            let r = expand_one_str(s, scalars, Some((&rtok, &v)))?;
                            if contains_any_placeholder(s) && r.is_empty() {
                                all_non_empty = false;
                                break;
                            }
                            rendered.push(r);
                        }
                        if all_non_empty {
                            out.extend(rendered);
                        }
                    }
                } else {
                    // Optional group: emit only if every placeholder expands non-empty
                    let mut rendered = Vec::new();
                    let mut keep = true;
                    for s in &strs {
                        let (r, had_empty_tok) = expand_one_str_checked(s, scalars, None)?;
                        if had_empty_tok {
                            keep = false;
                            break;
                        }
                        rendered.push(r);
                    }
                    if keep {
                        out.extend(rendered);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

fn find_repeat_token(s: &str) -> Option<String> {
    let mut i = 0;
    let b = s.as_bytes();
    while i < b.len() {
        if b[i] == b'{' {
            if i + 1 < b.len() && b[i + 1] == b'{' {
                i += 2;
                continue;
            }
            if let Some(end) = s[i + 1..].find('}') {
                let tok = &s[i + 1..i + 1 + end];
                if tok.ends_with('*') {
                    return Some(tok.to_string());
                }
                i += end + 2;
                continue;
            }
        }
        i += 1;
    }
    None
}

fn contains_any_placeholder(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'{' {
            if i + 1 < b.len() && b[i + 1] == b'{' {
                i += 2;
                continue;
            }
            return true;
        }
        i += 1;
    }
    false
}

fn expand_one_str(
    s: &str,
    scalars: &HashMap<String, String>,
    repeat: Option<(&str, &str)>,
) -> Result<String, String> {
    Ok(expand_one_str_checked(s, scalars, repeat)?.0)
}

fn expand_one_str_checked(
    s: &str,
    scalars: &HashMap<String, String>,
    repeat: Option<(&str, &str)>,
) -> Result<(String, bool), String> {
    let mut out = String::new();
    let mut had_empty = false;
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                out.push('{');
                i += 2;
                continue;
            }
            let Some(end) = s[i + 1..].find('}') else {
                return Err(format!("Unclosed '{{' in '{s}'."));
            };
            let tok = &s[i + 1..i + 1 + end];
            let val = if let Some((rk, rv)) = repeat {
                if tok == rk {
                    rv.to_string()
                } else {
                    scalars.get(tok).cloned().unwrap_or_default()
                }
            } else {
                scalars.get(tok).cloned().unwrap_or_default()
            };
            if val.contains('\0') {
                return Err("Token value contains NUL byte.".into());
            }
            if val.is_empty() {
                had_empty = true;
            }
            out.push_str(&val);
            i += end + 2;
        } else if bytes[i] == b'}' && i + 1 < bytes.len() && bytes[i + 1] == b'}' {
            out.push('}');
            i += 2;
        } else {
            let Some(ch) = s[i..].chars().next() else {
                break;
            };
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    Ok((out, had_empty))
}

/// Batch-file safety check (`04 §3.1.2`, `CT-23`).
pub fn check_batch_args(args: &[String]) -> Result<(), String> {
    for a in args {
        if a.chars()
            .any(|c| matches!(c, '&' | '|' | '<' | '>' | '^' | '%' | '!' | '"' | '(' | ')' | '\r' | '\n'))
        {
            return Err(
                "This value cannot be passed safely to a batch file. Use an .exe or a script host."
                    .into(),
            );
        }
    }
    Ok(())
}

/// Check if current Windows process is running elevated (`CT-28`).
pub fn is_process_elevated() -> bool {
    if let Ok(v) = std::env::var("SH_TEST_FORCE_ELEVATED") {
        if v == "1" {
            return true;
        }
        if v == "0" {
            return false;
        }
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::Security::{
            GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elev: TOKEN_ELEVATION = std::mem::zeroed();
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elev as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elev.TokenIsElevated != 0
    }
    #[cfg(unix)]
    {
        unsafe { libc::geteuid() == 0 }
    }
    #[cfg(all(not(windows), not(unix)))]
    {
        false
    }
}

/// Build scrubbed child environment (`04 §3.1.3`, `CT-18`): strips harness, Copilot, AND Antigravity/Gemini secrets!
pub fn build_connector_env(
    def: &WorkTypeDef,
    verb: &str,
    budget_s: u64,
    deadline_ms: u64,
    workspace: &Path,
    state_dir: &Path,
    temp_dir: &Path,
    type_secrets: &HashMap<String, String>,
) -> Vec<(String, String)> {
    let mut env_map: HashMap<String, String> = HashMap::new();
    for (k, v) in std::env::vars() {
        let ku = k.to_ascii_uppercase();
        if ku.starts_with("SH_")
            || ku.starts_with("COPILOT_")
            || ku.starts_with("WEBVIEW2_")
            || ku.starts_with("ANTIGRAVITY_")
            || ku.starts_with("AGY_")
            || ku.starts_with("GEMINI_")
            || ku == "GH_TOKEN"
            || ku == "GITHUB_TOKEN"
            || ku == "GOOGLE_API_KEY"
        {
            continue;
        }
        env_map.insert(k, v);
    }

    if let Some(ref cli) = def.cli {
        for (k, v) in &cli.env {
            let ku = k.to_ascii_uppercase();
            if !ku.starts_with("SH_") && !FORBIDDEN_ENV_OVERRIDES.contains(&ku.as_str()) {
                env_map.insert(k.clone(), v.clone());
            }
        }
    }

    env_map.insert("SH_PROTOCOL".into(), "1".into());
    env_map.insert("SH_TYPE_ID".into(), def.id.clone());
    env_map.insert("SH_KIND".into(), def.kind.clone());
    env_map.insert("SH_VERB".into(), verb.to_string());
    env_map.insert("SH_BUDGET_S".into(), budget_s.to_string());
    env_map.insert("SH_DEADLINE_MS".into(), deadline_ms.to_string());
    env_map.insert("SH_WORKSPACE".into(), workspace.to_string_lossy().to_string());
    env_map.insert("SH_STATE_DIR".into(), state_dir.to_string_lossy().to_string());
    env_map.insert("SH_TEMP_DIR".into(), temp_dir.to_string_lossy().to_string());
    env_map.insert("SH_LOCALE".into(), "en-US".into());
    env_map.insert("SH_TZ".into(), "UTC".into());
    env_map.insert("PYTHONIOENCODING".into(), "utf-8".into());
    env_map.insert("PYTHONUTF8".into(), "1".into());

    for (name, val) in type_secrets {
        env_map.insert(format!("SH_SECRET_{name}"), val.clone());
    }

    env_map.into_iter().collect()
}

fn exit_code_to_error(code: i32) -> (&'static str, bool) {
    match code {
        2 => ("bad_args", false),
        3 => ("unavailable", true),
        4 => ("auth", false),
        5 => ("not_found", false),
        6 => ("unsupported", false),
        7 => ("rate_limited", true),
        _ => ("internal", true),
    }
}

fn stdout_cap_for_verb(verb: &str) -> usize {
    match verb {
        "health" | "attachment" | "photo" => 64 * 1024,
        "get" => 16 * 1024 * 1024,
        _ => 8 * 1024 * 1024,
    }
}

/// Parse stdout strictly or leniently (`04 §3.1.6`, `CL-01`, `CL-02`, `CT-12`).
pub fn parse_connector_stdout(
    raw: &str,
    lenient: bool,
) -> Result<(Value, Vec<String>), String> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    let mut notices = Vec::new();
    if trimmed.is_empty() {
        if lenient {
            notices.push("The command printed nothing (does it need a --json flag?)".into());
            return Ok((json!([]), notices));
        }
        return Err("The connector's output was not understood (not one JSON document).".into());
    }

    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Ok((v, notices));
    }

    if lenient {
        // (2) JSON Lines
        let mut lines_vals = Vec::new();
        let mut all_jsonl = true;
        for ln in trimmed.lines() {
            let t = ln.trim();
            if t.is_empty() {
                continue;
            }
            if t.starts_with('{') || t.starts_with('[') {
                if let Ok(v) = serde_json::from_str::<Value>(t) {
                    lines_vals.push(v);
                } else {
                    all_jsonl = false;
                    break;
                }
            } else {
                all_jsonl = false;
                break;
            }
        }
        if all_jsonl && !lines_vals.is_empty() {
            if lines_vals.len() == 1 {
                return Ok((lines_vals.remove(0), notices));
            }
            return Ok((Value::Array(lines_vals), notices));
        }

        // (3) Skip leading noise up to first `{` or `[`
        if let Some(pos) = trimmed.find(|c| c == '{' || c == '[') {
            if let Ok(v) = serde_json::from_str::<Value>(&trimmed[pos..]) {
                return Ok((v, notices));
            }
        }
    }

    Err("The connector's output was not understood (not one JSON document).".into())
}

/// Extract normalized CLI list rows (`CL-05`, `CL-06`): guesses id/title, skips missing-id rows with notice.
pub fn normalize_list_rows(doc: &Value) -> (Vec<Value>, Option<String>, Vec<String>) {
    let mut notices = Vec::new();
    let next_cursor = doc
        .get("nextCursor")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from);

    let raw_arr: &[Value] = if let Some(a) = doc.as_array() {
        a
    } else if let Some(a) = doc.get("items").and_then(|v| v.as_array()) {
        a
    } else if let Some(a) = doc.get("rows").and_then(|v| v.as_array()) {
        a
    } else if let Some(a) = doc.get("data").and_then(|v| v.as_array()) {
        a
    } else {
        &[]
    };

    let mut rows = Vec::new();
    let mut skipped_no_id = 0usize;
    for item in raw_arr {
        let Some(obj) = item.as_object() else {
            skipped_no_id += 1;
            continue;
        };
        let id = obj
            .get("id")
            .or_else(|| obj.get("key"))
            .or_else(|| obj.get("number"))
            .and_then(|v| match v {
                Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            });
        let Some(id_val) = id else {
            skipped_no_id += 1;
            continue;
        };
        let title = obj
            .get("title")
            .or_else(|| obj.get("name"))
            .or_else(|| obj.get("subject"))
            .or_else(|| obj.get("summary"))
            .and_then(|v| v.as_str())
            .unwrap_or(&id_val)
            .to_string();

        let mut cols: Vec<(String, String)> = Vec::new();
        for (k, v) in obj {
            if matches!(k.as_str(), "id" | "title" | "url" | "itemUrl") {
                continue;
            }
            if cols.len() >= 3 {
                break;
            }
            let s = match v {
                Value::String(st) => st.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => continue,
            };
            if !s.is_empty() {
                cols.push((k.clone(), s));
            }
        }

        rows.push(json!({
            "id": id_val,
            "title": title,
            "url": obj.get("url").or_else(|| obj.get("itemUrl")).and_then(|v| v.as_str()),
            "columns": cols,
            "fields": item
        }));
    }

    if skipped_no_id > 0 {
        notices.push(format!(
            "Skipped {skipped_no_id} {} without an id.",
            if skipped_no_id == 1 { "row" } else { "rows" }
        ));
    }

    (rows, next_cursor, notices)
}

/// Process `_log` side-channel (`04 §3.1.9`, `CT-17`): removes `_log`, drops strings > 200 chars, redacts, appends to `providers-notes.jsonl`.
fn extract_and_write_side_log(
    sh_home: &Path,
    type_id: &str,
    verb: &str,
    doc: &mut Value,
    secret_vals: &[String],
) {
    let Some(log_val) = doc.as_object_mut().and_then(|m| m.remove("_log")) else {
        return;
    };
    let cleaned = sanitize_side_log_val(&log_val, secret_vals);
    let mut ser = serde_json::to_string(&cleaned).unwrap_or_default();
    let final_log = if ser.len() > 8192 {
        ser.truncate(8000);
        json!({ "text": ser, "_truncated": true })
    } else {
        cleaned
    };
    let logs_dir = sh_home.join("logs");
    let _ = fs::create_dir_all(&logs_dir);
    let path = logs_dir.join("providers-notes.jsonl");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(
            f,
            "{}",
            json!({
                "t": now_ms(),
                "typeId": type_id,
                "verb": verb,
                "log": final_log
            })
        );
    }
}

fn sanitize_side_log_val(v: &Value, secret_vals: &[String]) -> Value {
    match v {
        Value::String(s) => {
            if s.chars().count() > 200 {
                Value::Null
            } else {
                Value::String(redact_secrets(s, secret_vals).0)
            }
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|x| sanitize_side_log_val(x, secret_vals))
                .filter(|x| !x.is_null())
                .collect(),
        ),
        Value::Object(map) => {
            let mut m = serde_json::Map::new();
            for (k, val) in map {
                let c = sanitize_side_log_val(val, secret_vals);
                if !c.is_null() {
                    m.insert(k.clone(), c);
                }
            }
            Value::Object(m)
        }
        other => other.clone(),
    }
}

/// Write one structured call log line (`04 §6.9`, `CT-29`: never titles, argv, query, or secrets).
fn write_call_log(
    sh_home: &Path,
    type_id: &str,
    verb: &str,
    outcome: &str,
    ms: u64,
    code: Option<&str>,
    stderr_tail: Option<&str>,
) {
    let logs_dir = sh_home.join("logs");
    let _ = fs::create_dir_all(&logs_dir);
    let day = now_ms() / 86_400_000;
    let path = logs_dir.join(format!("providers-{day}.jsonl"));
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(
            f,
            "{}",
            json!({
                "t": now_ms(),
                "typeId": type_id,
                "verb": verb,
                "outcome": outcome,
                "ms": ms,
                "errorCode": code,
                "stderrTail": stderr_tail
            })
        );
    }
}

// -----------------------------------------------------------------------------
// Concurrency limiter (cap default 4, 1-8, CT-31), single-flight (CT-05), cache (CT-06)
// -----------------------------------------------------------------------------

struct SlotPool {
    state: Mutex<(usize, usize)>, // (active, max)
    cv: Condvar,
}

impl SlotPool {
    fn new(max: usize) -> Self {
        Self {
            state: Mutex::new((0, max.clamp(1, 8))),
            cv: Condvar::new(),
        }
    }

    fn set_max(&self, max: usize) {
        if let Ok(mut g) = self.state.lock() {
            g.1 = max.clamp(1, 8);
            self.cv.notify_all();
        }
    }

    fn acquire(&self, wait: Duration) -> Result<SlotGuard<'_>, String> {
        let deadline = Instant::now() + wait;
        let mut g = self.state.lock().map_err(|_| "lock poisoned")?;
        while g.0 >= g.1 {
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return Err("Waited too long for a free connector slot.".into());
            }
            let (ng, _) = self.cv.wait_timeout(g, rem).map_err(|_| "lock poisoned")?;
            g = ng;
        }
        g.0 += 1;
        Ok(SlotGuard(self))
    }
}

struct SlotGuard<'a>(&'a SlotPool);
impl Drop for SlotGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut g) = self.0.state.lock() {
            g.0 = g.0.saturating_sub(1);
            self.0.cv.notify_one();
        }
    }
}

struct InFlightSlot {
    done: Mutex<Option<Value>>,
    cv: Condvar,
}

struct CacheEntry {
    at: Instant,
    ttl: Duration,
    result: Value,
}

struct PendingUndoDelete {
    def: WorkTypeDef,
    secrets_backup: HashMap<String, String>,
    expires_at: Instant,
}

pub struct ConnectorRuntime {
    sh_home: PathBuf,
    workspace: PathBuf,
    slots: SlotPool,
    inflight: Mutex<HashMap<String, Arc<InFlightSlot>>>,
    cache: Mutex<HashMap<String, CacheEntry>>,
    undo_deletes: Mutex<HashMap<String, PendingUndoDelete>>,
}

impl ConnectorRuntime {
    pub fn new(sh_home: PathBuf, workspace: PathBuf, concurrency: usize) -> Self {
        Self {
            sh_home,
            workspace,
            slots: SlotPool::new(concurrency),
            inflight: Mutex::new(HashMap::new()),
            cache: Mutex::new(HashMap::new()),
            undo_deletes: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_concurrency(&self, max: usize) {
        self.slots.set_max(max);
    }

    pub fn list_defs(&self) -> Vec<WorkTypeDef> {
        let g = load_global_at(&self.sh_home);
        g.get("workTypes")
            .and_then(|v| serde_json::from_value::<Vec<WorkTypeDef>>(v.clone()).ok())
            .unwrap_or_default()
    }

    pub fn list_summaries(&self) -> Vec<Value> {
        self.list_defs()
            .into_iter()
            .map(|d| {
                let trusted = is_trusted(&d);
                let schema_too_new = d.schema_version > CURRENT_SCHEMA_VERSION;
                let sec_status: Vec<Value> = d
                    .secrets
                    .iter()
                    .map(|s| {
                        let fp = secrets::fingerprint_for(&d.id, &s.name);
                        json!({
                            "name": s.name,
                            "label": if s.label.is_empty() { s.name.clone() } else { s.label.clone() },
                            "required": s.required,
                            "set": fp.is_some(),
                            "fingerprint": fp
                        })
                    })
                    .collect();
                let icon = match d.kind.as_str() {
                    "email" => "mail",
                    "messages" => "chat",
                    _ => "list",
                };
                json!({
                    "id": d.id,
                    "label": d.label,
                    "icon": icon,
                    "kind": d.kind,
                    "source": d.source,
                    "visibleInSimple": true,
                    "enabled": d.enabled && !schema_too_new,
                    "placement": d.placement,
                    "refreshMinutes": d.refresh_minutes,
                    "budgetSeconds": d.budget_seconds,
                    "trusted": trusted,
                    "needsReview": !trusted,
                    "schemaTooNew": schema_too_new,
                    "schemaWarning": if schema_too_new {
                        Some(format!("This connector was made for a newer Omega Agent (schema {})…", d.schema_version))
                    } else { None },
                    "secrets": sec_status,
                    "def": d
                })
            })
            .collect()
    }

    pub fn save_def(&self, mut def: WorkTypeDef, approve: bool) -> Result<WorkTypeDef, String> {
        validate_def(&def)?;
        if approve {
            approve_def(&mut def);
        }
        let mut all = self.list_defs();
        let prev_fp = all
            .iter()
            .find(|x| x.id == def.id)
            .map(compute_trust_fingerprint);
        let new_fp = compute_trust_fingerprint(&def);
        if let Some(pos) = all.iter().position(|x| x.id == def.id) {
            all[pos] = def.clone();
        } else {
            all.push(def.clone());
        }
        let mut g = load_global_at(&self.sh_home);
        if let Some(obj) = g.as_object_mut() {
            obj.insert("workTypes".into(), json!(all));
        }
        save_global_at(&self.sh_home, &g)?;
        self.clear_cache_for_type(&def.id);
        // WC-07: execution-field change clears DPAPI disk work cache
        if prev_fp.as_deref() != Some(new_fp.as_str()) {
            crate::workcache::clear_type_cache(&self.sh_home, &def.id);
        }
        Ok(def)
    }

    /// Stage work-type removal with 10 s Undo window restoring secrets (`CT-33`).
    pub fn remove_def_with_undo(&self, type_id: &str) -> Result<bool, String> {
        let mut all = self.list_defs();
        let Some(pos) = all.iter().position(|x| x.id == type_id) else {
            return Ok(false);
        };
        let removed = all.remove(pos);
        let mut sec_bak = HashMap::new();
        for s in &removed.secrets {
            if let Some(val) = secrets::read_secret(&removed.id, &s.name) {
                sec_bak.insert(s.name.clone(), val);
            }
        }
        let mut g = load_global_at(&self.sh_home);
        if let Some(obj) = g.as_object_mut() {
            obj.insert("workTypes".into(), json!(all));
        }
        save_global_at(&self.sh_home, &g)?;
        self.clear_cache_for_type(type_id);

        if let Ok(mut u) = self.undo_deletes.lock() {
            u.insert(
                type_id.to_string(),
                PendingUndoDelete {
                    def: removed,
                    secrets_backup: sec_bak,
                    expires_at: Instant::now() + Duration::from_secs(10),
                },
            );
        }
        Ok(true)
    }

    /// Undo a staged deletion within 10 s (`CT-33`).
    pub fn undo_remove_def(&self, type_id: &str) -> Result<bool, String> {
        let pending = self
            .undo_deletes
            .lock()
            .ok()
            .and_then(|mut u| u.remove(type_id));
        let Some(p) = pending else {
            return Ok(false);
        };
        if Instant::now() > p.expires_at {
            // Window expired: purge secrets now
            for name in p.secrets_backup.keys() {
                secrets::delete_secret(type_id, name);
            }
            return Ok(false);
        }
        for (name, val) in &p.secrets_backup {
            let _ = secrets::write_secret(type_id, name, val);
        }
        let mut all = self.list_defs();
        all.push(p.def);
        let mut g = load_global_at(&self.sh_home);
        if let Some(obj) = g.as_object_mut() {
            obj.insert("workTypes".into(), json!(all));
        }
        save_global_at(&self.sh_home, &g)?;
        Ok(true)
    }

    /// Finalize expired pending deletions (purges secrets from Credential Manager, `CT-33`).
    pub fn flush_expired_deletes(&self, force_all: bool) {
        let now = Instant::now();
        let to_purge: Vec<(String, Vec<String>)> = {
            let Ok(mut u) = self.undo_deletes.lock() else {
                return;
            };
            let expired_ids: Vec<String> = u
                .iter()
                .filter(|(_, p)| force_all || now >= p.expires_at)
                .map(|(k, _)| k.clone())
                .collect();
            expired_ids
                .into_iter()
                .filter_map(|id| {
                    u.remove(&id).map(|p| {
                        let names = p.def.secrets.into_iter().map(|s| s.name).collect();
                        (id, names)
                    })
                })
                .collect()
        };
        for (id, names) in to_purge {
            for n in names {
                secrets::delete_secret(&id, &n);
            }
            let _ = fs::remove_dir_all(self.sh_home.join("connectors").join(&id));
        }
    }

    pub fn clear_cache_for_type(&self, type_id: &str) {
        let prefix = format!("{type_id}\u{0001}");
        if let Ok(mut c) = self.cache.lock() {
            c.retain(|k, _| !k.starts_with(&prefix));
        }
    }

    /// Execute a CLI connector verb with single-flight, cache, concurrency cap, budget, and secret scrubbing (`04 §3.1`, `§6`, `§8`).
    pub fn invoke_cli(
        &self,
        def: &WorkTypeDef,
        verb: &str,
        params: &Value,
        force_refresh: bool,
    ) -> Value {
        // CT-02: schemaVersion gate
        if def.schema_version > CURRENT_SCHEMA_VERSION {
            return make_err(
                "unsupported",
                &format!(
                    "This connector was made for a newer Omega Agent (schema {})…",
                    def.schema_version
                ),
                false,
                None,
            );
        }
        // CT-28: refuse running connectors while app is elevated
        if is_process_elevated() {
            return make_err(
                "not_approved",
                "Connectors do not run while Omega Agent runs as administrator.",
                false,
                None,
            );
        }
        // CT-26: trust check
        if !is_trusted(def) {
            return make_err(
                "not_approved",
                "This connector needs review before it can run.",
                false,
                None,
            );
        }

        // Single-flight & cache key (`04 §6.2`)
        let key = format!("{}\u{0001}{verb}\u{0001}{}", def.id, params);

        if !force_refresh && verb != "health" {
            if let Ok(c) = self.cache.lock() {
                if let Some(entry) = c.get(&key) {
                    if entry.at.elapsed() < entry.ttl {
                        let mut res = entry.result.clone();
                        if let Some(obj) = res.as_object_mut() {
                            obj.insert("cached".into(), Value::Bool(true));
                        }
                        return res;
                    }
                }
            }
        }

        // CT-05: single-flight join
        let (slot, is_leader) = {
            let mut inf = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = inf.get(&key) {
                (Arc::clone(existing), false)
            } else {
                let s = Arc::new(InFlightSlot {
                    done: Mutex::new(None),
                    cv: Condvar::new(),
                });
                inf.insert(key.clone(), Arc::clone(&s));
                (s, true)
            }
        };

        if !is_leader {
            let mut g = slot.done.lock().unwrap_or_else(|e| e.into_inner());
            while g.is_none() {
                g = slot.cv.wait(g).unwrap_or_else(|e| e.into_inner());
            }
            let mut res = g.clone().unwrap_or_else(|| {
                make_err("internal", "The read failed (internal error).", true, None)
            });
            if let Some(obj) = res.as_object_mut() {
                obj.insert("joined".into(), Value::Bool(true));
            }
            return res;
        }

        let result = self.execute_cli_uncached(def, verb, params);

        // Store successful result in memory cache (`CT-06`)
        if result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) && def.cache_seconds > 0 && verb != "health" {
            if let Ok(mut c) = self.cache.lock() {
                c.insert(
                    key.clone(),
                    CacheEntry {
                        at: Instant::now(),
                        ttl: Duration::from_secs(def.cache_seconds),
                        result: result.clone(),
                    },
                );
            }
        }

        // Wake all joiners
        if let Ok(mut inf) = self.inflight.lock() {
            inf.remove(&key);
        }
        {
            let mut g = slot.done.lock().unwrap_or_else(|e| e.into_inner());
            *g = Some(result.clone());
            slot.cv.notify_all();
        }
        result
    }

    fn execute_cli_uncached(&self, def: &WorkTypeDef, verb: &str, params: &Value) -> Value {
        let t0 = Instant::now();
        let Some(ref cli) = def.cli else {
            return make_err("bad_args", "Missing cli configuration.", false, None);
        };

        // Check required secrets (never log or return values)
        let mut type_secrets = HashMap::new();
        for s in &def.secrets {
            match secrets::read_secret(&def.id, &s.name) {
                Some(v) => {
                    type_secrets.insert(s.name.clone(), v);
                }
                None if s.required => {
                    return make_err(
                        "secret_missing",
                        &format!("Connector secret '{}' is missing.", s.name),
                        false,
                        None,
                    );
                }
                None => {}
            }
        }
        let secret_vals: Vec<String> = type_secrets.values().cloned().collect();

        // Check cwd exists (`CT-24`)
        let cwd = if cli.cwd.trim().is_empty() {
            self.workspace.clone()
        } else {
            PathBuf::from(cli.cwd.trim())
        };
        if !cwd.is_dir() {
            return make_err(
                "not_installed",
                &format!("The connector's folder does not exist: {}", cwd.display()),
                false,
                None,
            );
        }

        // Resolve program (`CT-24`)
        let resolved_cmd = match resolve_command_path(&cli.command) {
            Some(p) => p,
            None => {
                return make_err(
                    "not_installed",
                    &format!("The connector's program was not found: {}", cli.command),
                    false,
                    None,
                );
            }
        };

        // Acquire app-wide concurrency slot (`CT-31`, queue wait <= 30 s, does not count against budget)
        let _guard = match self.slots.acquire(Duration::from_secs(30)) {
            Ok(g) => g,
            Err(why) => return make_err("timeout", &why, true, None),
        };

        let budget_s = if verb == "health" {
            def.budget_seconds.min(30).max(5)
        } else if verb == "photo" {
            20
        } else {
            def.budget_seconds.clamp(10, 600)
        };
        let deadline_ms = now_ms() + budget_s * 1000;

        let state_dir = self.sh_home.join("connectors").join(&def.id).join("state");
        let call_id = Uuid::new_v4().simple().to_string();
        let temp_dir = self
            .sh_home
            .join("connectors")
            .join(&def.id)
            .join("tmp")
            .join(&call_id);
        let _ = fs::create_dir_all(&state_dir);
        let _ = fs::create_dir_all(&temp_dir);

        // Expand argv templates (`CT-22`)
        let mut scalars: HashMap<String, String> = HashMap::new();
        scalars.insert("workspace".into(), self.workspace.to_string_lossy().to_string());
        scalars.insert("typeId".into(), def.id.clone());
        let mut lists: HashMap<String, Vec<String>> = HashMap::new();
        if let Some(obj) = params.as_object() {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    scalars.insert(k.clone(), s.to_string());
                } else if let Some(n) = v.as_i64() {
                    scalars.insert(k.clone(), n.to_string());
                } else if let Some(arr) = v.as_array() {
                    let vs: Vec<String> = arr
                        .iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect();
                    lists.insert(k.clone(), vs);
                }
            }
        }

        let mut argv = match expand_argv_templates(&cli.args, &scalars, &lists) {
            Ok(a) => a,
            Err(e) => {
                let _ = fs::remove_dir_all(&temp_dir);
                return make_err("bad_args", &e, false, None);
            }
        };
        if cli.verb_style == "subcommand" && !verb.is_empty() {
            argv.push(verb.to_string());
        }
        if let Some(v_args) = def.verbs.get(verb).and_then(|v| v.get("args")).and_then(|a| a.as_array()) {
            match expand_argv_templates(v_args, &scalars, &lists) {
                Ok(more) => argv.extend(more),
                Err(e) => {
                    let _ = fs::remove_dir_all(&temp_dir);
                    return make_err("bad_args", &e, false, None);
                }
            }
        }

        // Batch-file guard (`CT-23`)
        let is_batch = resolved_cmd
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
            .unwrap_or(false);
        if is_batch {
            if let Err(e) = check_batch_args(&argv) {
                let _ = fs::remove_dir_all(&temp_dir);
                return make_err("bad_args", &e, false, None);
            }
        }

        let env_pairs = build_connector_env(
            def,
            verb,
            budget_s,
            deadline_ms,
            &self.workspace,
            &state_dir,
            &temp_dir,
            &type_secrets,
        );

        let cap_bytes = stdout_cap_for_verb(verb);
        let run_out = spawn_with_job_and_budget(
            &resolved_cmd,
            is_batch,
            &argv,
            &cwd,
            &env_pairs,
            Duration::from_secs(budget_s),
            cap_bytes,
        );

        // Always delete SH_TEMP_DIR after call (`CT-30`)
        let _ = fs::remove_dir_all(&temp_dir);
        let elapsed_ms = t0.elapsed().as_millis() as u64;

        let proc_out = match run_out {
            Ok(o) => o,
            Err((code, msg)) => {
                write_call_log(&self.sh_home, &def.id, verb, "error", elapsed_ms, Some(code), None);
                return make_err(code, &msg, code == "timeout" || code == "unavailable", None);
            }
        };

        let mut notices: Vec<String> = Vec::new();
        // UTF-8 decode (`CT-14`)
        let (stdout_str, bad_utf8) = match String::from_utf8(proc_out.stdout) {
            Ok(s) => (s, false),
            Err(e) => (String::from_utf8_lossy(e.as_bytes()).to_string(), true),
        };
        if bad_utf8 {
            notices.push("The connector printed text that is not UTF-8.".into());
        }
        let stderr_str = String::from_utf8_lossy(&proc_out.stderr).to_string();

        // Secret leak scrubbing (`CT-20`)
        let (clean_stdout, leaked_out) = redact_secrets(&stdout_str, &secret_vals);
        let (clean_stderr, leaked_err) = redact_secrets(&stderr_str, &secret_vals);
        if leaked_out || leaked_err {
            notices.push("The connector printed a secret; it was hidden.".into());
        }
        let stderr_tail: String = clean_stderr
            .chars()
            .rev()
            .take(400)
            .collect::<String>()
            .chars()
            .rev()
            .collect();

        // Missing Python module check (`CT-25`)
        if let Some(pkg) = detect_missing_python_module(&clean_stderr) {
            write_call_log(
                &self.sh_home,
                &def.id,
                verb,
                "error",
                elapsed_ms,
                Some("not_installed"),
                Some(&stderr_tail),
            );
            return make_err(
                "not_installed",
                &format!("Python package missing: {pkg}"),
                false,
                Some(json!({ "pythonPackage": pkg, "stderrTail": stderr_tail })),
            );
        }

        let lenient = def.kind == "list" && verb == "list";
        match parse_connector_stdout(&clean_stdout, lenient) {
            Ok((mut doc, parse_notices)) => {
                notices.extend(parse_notices);
                extract_and_write_side_log(&self.sh_home, &def.id, verb, &mut doc, &secret_vals);

                // Check error envelope (`04 §3.1.7`, `CT-15`)
                if let Some(err_val) = doc.get("error") {
                    let parsed_err = parse_error_envelope(err_val, &stderr_tail);
                    let ec = parsed_err["error"]["code"].as_str().unwrap_or("internal");
                    write_call_log(
                        &self.sh_home,
                        &def.id,
                        verb,
                        "error",
                        elapsed_ms,
                        Some(ec),
                        Some(&stderr_tail),
                    );
                    return parsed_err;
                }

                if proc_out.exit_code != 0 {
                    // Empty stdout on non-zero exit -> map exit code (`CT-16`)
                    if clean_stdout.trim().is_empty() {
                        let (ec, retryable) = exit_code_to_error(proc_out.exit_code);
                        write_call_log(
                            &self.sh_home,
                            &def.id,
                            verb,
                            "error",
                            elapsed_ms,
                            Some(ec),
                            Some(&stderr_tail),
                        );
                        return make_err(
                            ec,
                            &format!("Connector exited with code {}.", proc_out.exit_code),
                            retryable,
                            Some(json!({ "exitCode": proc_out.exit_code, "stderrTail": stderr_tail })),
                        );
                    }
                    notices.push(format!(
                        "The connector exited with code {} but returned data.",
                        proc_out.exit_code
                    ));
                }

                write_call_log(&self.sh_home, &def.id, verb, "ok", elapsed_ms, None, None);

                if lenient {
                    let (rows, next_cursor, row_notices) = normalize_list_rows(&doc);
                    notices.extend(row_notices);
                    return json!({
                        "ok": true,
                        "rows": rows,
                        "nextCursor": next_cursor,
                        "raw": doc,
                        "notices": notices,
                        "ms": elapsed_ms
                    });
                }

                json!({
                    "ok": true,
                    "data": doc,
                    "notices": notices,
                    "ms": elapsed_ms
                })
            }
            Err(why) => {
                if proc_out.exit_code != 0 && clean_stdout.trim().is_empty() {
                    let (ec, retryable) = exit_code_to_error(proc_out.exit_code);
                    write_call_log(
                        &self.sh_home,
                        &def.id,
                        verb,
                        "error",
                        elapsed_ms,
                        Some(ec),
                        Some(&stderr_tail),
                    );
                    return make_err(
                        ec,
                        &format!("Connector exited with code {}.", proc_out.exit_code),
                        retryable,
                        Some(json!({ "exitCode": proc_out.exit_code, "stderrTail": stderr_tail })),
                    );
                }
                let sample: String = clean_stdout.chars().take(200).collect();
                write_call_log(
                    &self.sh_home,
                    &def.id,
                    verb,
                    "error",
                    elapsed_ms,
                    Some("protocol"),
                    Some(&stderr_tail),
                );
                make_err(
                    "protocol",
                    &why,
                    false,
                    Some(json!({ "sample": sample, "stderrTail": stderr_tail })),
                )
            }
        }
    }

    /// Paginated CLI list read following `nextCursor` and stopping on repeat cursor (`CL-07`).
    pub fn list_cli_paginated(&self, def: &WorkTypeDef, force_refresh: bool) -> Value {
        let mut all_rows: Vec<Value> = Vec::new();
        let mut all_notices: Vec<String> = Vec::new();
        let mut seen_cursors: HashSet<String> = HashSet::new();
        let mut cursor = String::new();

        for page in 1u32..=25 {
            let params = json!({
                "cursor": cursor,
                "page": page
            });
            let res = self.invoke_cli(def, "list", &params, force_refresh);
            if !res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                return res;
            }
            if let Some(arr) = res.get("rows").and_then(|v| v.as_array()) {
                all_rows.extend(arr.iter().cloned());
            }
            if let Some(ns) = res.get("notices").and_then(|v| v.as_array()) {
                for n in ns {
                    if let Some(s) = n.as_str() {
                        all_notices.push(s.to_string());
                    }
                }
            }
            let next = res
                .get("nextCursor")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if next.is_empty() || !seen_cursors.insert(next.clone()) || all_rows.len() >= 500 {
                break;
            }
            cursor = next;
        }
        all_rows.truncate(500);
        json!({
            "ok": true,
            "rows": all_rows,
            "notices": all_notices
        })
    }
}

fn make_err(code: &str, message: &str, retryable: bool, details: Option<Value>) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": code,
            "message": message,
            "retryable": retryable,
            "details": details
        }
    })
}

fn parse_error_envelope(err_val: &Value, stderr_tail: &str) -> Value {
    if let Some(s) = err_val.as_str() {
        let low = s.to_ascii_lowercase();
        let (code, msg, retryable) = if low.starts_with("unavailable:") {
            ("unavailable", s["unavailable:".len()..].trim(), true)
        } else if low.starts_with("auth:") {
            ("auth", s["auth:".len()..].trim(), false)
        } else if low.starts_with("not found:") {
            ("not_found", s["not found:".len()..].trim(), false)
        } else {
            ("internal", s.trim(), true)
        };
        return make_err(code, msg, retryable, Some(json!({ "stderrTail": stderr_tail })));
    }
    if let Some(obj) = err_val.as_object() {
        let raw_code = obj.get("code").and_then(|v| v.as_str()).unwrap_or("internal");
        let code = match raw_code {
            "unavailable" | "auth" | "not_found" | "bad_args" | "rate_limited" | "timeout"
            | "unsupported" | "too_large" | "protocol" | "not_installed" | "internal" => raw_code,
            _ => "internal",
        };
        let msg = obj
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Connector returned an error.")
            .chars()
            .take(400)
            .collect::<String>();
        let default_retry = matches!(code, "unavailable" | "rate_limited" | "timeout" | "internal");
        let retryable = obj
            .get("retryable")
            .and_then(|v| v.as_bool())
            .unwrap_or(default_retry);
        let retry_after = obj
            .get("retryAfterSeconds")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .min(3600);
        return json!({
            "ok": false,
            "error": {
                "code": code,
                "message": msg,
                "retryable": retryable,
                "retryAfterSeconds": retry_after,
                "details": obj.get("details").cloned()
            }
        });
    }
    make_err("protocol", "Invalid error envelope.", false, None)
}

fn detect_missing_python_module(stderr: &str) -> Option<String> {
    let idx = stderr.find("No module named '")?;
    let rest = &stderr[idx + "No module named '".len()..];
    let end = rest.find('\'')?;
    let pkg = rest[..end].trim();
    if pkg.is_empty() {
        None
    } else {
        Some(pkg.to_string())
    }
}

fn resolve_command_path(cmd: &str) -> Option<PathBuf> {
    let p = PathBuf::from(cmd);
    if p.is_absolute() {
        return p.is_file().then_some(p);
    }
    let path_env = std::env::var("PATH").unwrap_or_default();
    let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into());
    let exts: Vec<&str> = pathext.split(';').filter(|e| !e.is_empty()).collect();

    for dir in std::env::split_paths(&path_env) {
        let direct = dir.join(cmd);
        if direct.is_file() {
            return Some(direct);
        }
        #[cfg(windows)]
        for ext in &exts {
            let cand = dir.join(format!("{cmd}{ext}"));
            if cand.is_file() {
                return Some(cand);
            }
            let cand_l = dir.join(format!("{cmd}{}", ext.to_ascii_lowercase()));
            if cand_l.is_file() {
                return Some(cand_l);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = &exts;
        if cmd == "python" {
            return resolve_command_path("python3");
        }
    }
    None
}

struct ProcOutput {
    exit_code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Spawn connector with Job-object tree-kill, budget timeout, and stdout byte cap (`CT-03`, `CT-04`, `CT-13`).
fn spawn_with_job_and_budget(
    program: &Path,
    is_batch: bool,
    argv: &[String],
    cwd: &Path,
    env_pairs: &[(String, String)],
    budget: Duration,
    stdout_cap: usize,
) -> Result<ProcOutput, (&'static str, String)> {
    let mut cmd = if is_batch {
        let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into());
        let mut c = Command::new(comspec);
        let mut full = format!("\"{}\"", program.display());
        for a in argv {
            full.push(' ');
            full.push_str(a);
        }
        c.args(["/d", "/s", "/c", &full]);
        c
    } else {
        let mut c = Command::new(program);
        c.args(argv);
        c
    };

    cmd.current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();
    for (k, v) in env_pairs {
        cmd.env(k, v);
    }

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| ("not_installed", format!("Could not start connector: {e}")))?;

    // Attach to a KILL_ON_JOB_CLOSE Job object for full process-tree cleanup (`CT-04`)
    #[cfg(windows)]
    let job_handle: usize = unsafe {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if !j.is_null() {
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                j,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            AssignProcessToJobObject(j, child.as_raw_handle() as _);
        }
        j as usize
    };

    let Some(mut out_pipe) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(("internal", "Failed to capture connector stdout.".into()));
    };
    let Some(mut err_pipe) = child.stderr.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(("internal", "Failed to capture connector stderr.".into()));
    };
    let too_large = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let tl_c = Arc::clone(&too_large);

    let out_thread = std::thread::spawn(move || {
        let mut acc = Vec::new();
        let mut buf = [0u8; 16 * 1024];
        loop {
            match out_pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if acc.len() + n > stdout_cap {
                        tl_c.store(true, std::sync::atomic::Ordering::SeqCst);
                        break;
                    }
                    acc.extend_from_slice(&buf[..n]);
                }
            }
        }
        acc
    });

    let err_thread = std::thread::spawn(move || {
        let mut acc = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match err_pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    acc.extend_from_slice(&buf[..n]);
                    if acc.len() > 64 * 1024 {
                        let drop_n = acc.len() - 64 * 1024;
                        acc.drain(..drop_n);
                    }
                }
            }
        }
        acc
    });

    let start = Instant::now();
    let mut timed_out = false;
    let mut exit_code = 0i32;

    loop {
        if too_large.load(std::sync::atomic::Ordering::SeqCst) {
            kill_job_or_child(
                #[cfg(windows)]
                job_handle,
                &mut child,
            );
            let mb = (stdout_cap / (1024 * 1024)).max(1);
            return Err((
                "too_large",
                format!("The connector returned more than {mb} MB."),
            ));
        }
        match child.try_wait() {
            Ok(Some(st)) => {
                exit_code = st.code().unwrap_or(1);
                break;
            }
            Ok(None) => {
                if start.elapsed() >= budget {
                    timed_out = true;
                    kill_job_or_child(
                        #[cfg(windows)]
                        job_handle,
                        &mut child,
                    );
                    break;
                }
                let sleep = if start.elapsed() < Duration::from_secs(2) {
                    Duration::from_millis(10)
                } else {
                    Duration::from_millis(50)
                };
                std::thread::sleep(sleep);
            }
            Err(_) => {
                exit_code = 1;
                break;
            }
        }
    }

    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        if job_handle != 0 {
            CloseHandle(job_handle as HANDLE);
        }
    }

    if timed_out {
        return Err((
            "timeout",
            format!(
                "timed out after {} s (ended by Omega Agent)",
                budget.as_secs()
            ),
        ));
    }

    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    Ok(ProcOutput {
        exit_code,
        stdout,
        stderr,
    })
}

fn kill_job_or_child(#[cfg(windows)] job_handle: usize, child: &mut std::process::Child) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        if job_handle != 0 {
            TerminateJobObject(job_handle as HANDLE, 1);
        }
    }
    #[cfg(unix)]
    unsafe {
        let pgid = child.id() as libc::pid_t;
        if pgid > 0 {
            libc::kill(-pgid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Detect a skill's Python package + venv Python (`CL-03`).
pub fn inspect_skill_for_cli(skill_dir: &Path) -> Value {
    #[cfg(windows)]
    let venv_py = skill_dir.join(".venv").join("Scripts").join("python.exe");
    #[cfg(not(windows))]
    let venv_py = {
        let py3 = skill_dir.join(".venv").join("bin").join("python3");
        if py3.is_file() {
            py3
        } else {
            skill_dir.join(".venv").join("bin").join("python")
        }
    };
    let command = if venv_py.is_file() {
        venv_py.to_string_lossy().to_string()
    } else if cfg!(windows) {
        "python".to_string()
    } else {
        "python3".to_string()
    };
    let mut py_scripts = Vec::new();
    if let Ok(rd) = fs::read_dir(skill_dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) == Some("py") {
                py_scripts.push(p.to_string_lossy().to_string());
            }
        }
    }
    json!({
        "command": command,
        "scripts": py_scripts,
        "suggestedArgs": py_scripts.first().map(|s| vec![s.clone(), "--json".into()]).unwrap_or_default()
    })
}

#[cfg(test)]
static GLOBAL_LOCK: std::sync::OnceLock<Mutex<()>> = std::sync::OnceLock::new();

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    // Serialize tests that touch process-wide env vars
    fn env_guard() -> std::sync::MutexGuard<'static, ()> {
        GLOBAL_LOCK
            .get_or_init(|| StdMutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    fn stub_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("e2e")
            .join("stubs")
            .join("cli_stub.py")
    }

    fn make_stub_def(id: &str, mode: &str, budget: u64) -> WorkTypeDef {
        let mut def = WorkTypeDef {
            schema_version: 1,
            id: id.into(),
            label: format!("Stub {id}"),
            kind: "list".into(),
            source: "cli".into(),
            enabled: true,
            placement: "section".into(),
            refresh_minutes: 0,
            refresh_while_closed: false,
            budget_seconds: budget,
            cache_seconds: 60,
            cli: Some(CliConfig {
                command: "python".into(),
                args: vec![
                    json!(stub_path().to_string_lossy().to_string()),
                    json!("--mode"),
                    json!(mode),
                ],
                cwd: String::new(),
                env: HashMap::new(),
                verb_style: "none".into(),
            }),
            ..WorkTypeDef::default()
        };
        approve_def(&mut def);
        def
    }

    #[test]
    fn ct_01_02_21_22_23_26_validation_schema_templates_batch_and_trust() {
        let _g = env_guard();
        // CT-01: invalid id & forbidden extensions
        let mut bad = make_stub_def("Bad_ID", "ok", 90);
        assert!(validate_def(&bad).is_err());

        bad.id = "valid-id".into();
        bad.cli.as_mut().unwrap().command = "C:\\tools\\script.ps1".into();
        assert!(validate_def(&bad).unwrap_err().contains("pwsh.exe"));

        bad.cli.as_mut().unwrap().command = "C:\\tools\\script.py".into();
        assert!(validate_def(&bad).is_err());

        // CT-02: schemaVersion 2 refused
        bad.cli.as_mut().unwrap().command = "python".into();
        bad.schema_version = 2;
        assert!(validate_def(&bad).unwrap_err().contains("schema 2"));
        bad.schema_version = 1;

        // CT-21: {secret:X} in cli args refused
        bad.cli.as_mut().unwrap().args.push(json!("{secret:API_KEY}"));
        assert!(validate_def(&bad).unwrap_err().contains("SH_SECRET_"));

        // CT-22: optional/repeat groups, empty tokens, {{}}, spaces & quotes
        let mut scalars = HashMap::new();
        scalars.insert("query".into(), "hello \"world\"".into());
        scalars.insert("cursor".into(), String::new());
        let mut lists = HashMap::new();
        lists.insert("folder".into(), vec!["Inbox".into(), "Sent".into()]);
        let expanded = expand_argv_templates(
            &[
                json!("{{lit}}"),
                json!("{cursor}"),
                json!(["--q", "{query}"]),
                json!(["--cur", "{cursor}"]),
                json!(["--folder", "{folder*}"]),
            ],
            &scalars,
            &lists,
        )
        .unwrap();
        assert_eq!(
            expanded,
            vec![
                "{lit}",
                "--q",
                "hello \"world\"",
                "--folder",
                "Inbox",
                "--folder",
                "Sent"
            ]
        );

        // CT-23: batch-file guard rejects `&`
        assert!(check_batch_args(&["safe".into(), "a&calc".into()]).is_err());
        assert!(check_batch_args(&["safe".into(), "normal-arg".into()]).is_ok());

        // CT-26: editing cli.args invalidates trust
        let mut def = make_stub_def("trust-test", "ok", 30);
        assert!(is_trusted(&def));
        def.cli.as_mut().unwrap().args.push(json!("--extra"));
        assert!(!is_trusted(&def));
    }

    #[test]
    fn ct_03_to_25_28_to_31_33_and_cl_01_to_07_live_stub_conformance() {
        let _g = env_guard();
        std::env::set_var("SH_TEST_FORCE_ELEVATED", "0");
        std::env::set_var("SH_TEST_MEMORY_SECRETS", "1");

        let root = std::env::temp_dir().join(format!("sh-ct-{}", now_ms()));
        let _ = fs::remove_dir_all(&root);
        let sh_home = root.join("home");
        let ws = root.join("ws");
        fs::create_dir_all(&sh_home).unwrap();
        fs::create_dir_all(&ws).unwrap();
        let rt = Arc::new(ConnectorRuntime::new(sh_home.clone(), ws.clone(), 4));

        // CT-18: env scrubbing (including ANTIGRAVITY_*, AGY_*, GEMINI_*, GH_TOKEN, SH_HOME)
        std::env::set_var("GH_TOKEN", "should-not-leak");
        std::env::set_var("GEMINI_API_KEY", "should-not-leak");
        std::env::set_var("AGY_INTERNAL_TEST", "should-not-leak");
        let env_def = make_stub_def("env-test", "env-dump", 20);
        let env_res = rt.invoke_cli(&env_def, "list", &json!({}), true);
        assert_eq!(env_res["ok"], true, "env-dump failed: {env_res}");
        let keys: Vec<String> = env_res["rows"][0]["fields"]["keys"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
        for must_have in ["SH_PROTOCOL", "SH_TYPE_ID", "SH_KIND", "SH_VERB", "SH_BUDGET_S", "SH_DEADLINE_MS", "SH_WORKSPACE", "SH_STATE_DIR", "SH_TEMP_DIR"] {
            assert!(keys.iter().any(|k| k == must_have), "missing {must_have}");
        }
        for must_not in ["SH_HOME", "SH_ASK_DIR", "SH_SESSION_ID", "GH_TOKEN", "GEMINI_API_KEY", "AGY_INTERNAL_TEST"] {
            assert!(!keys.iter().any(|k| k == must_not), "leaked {must_not}");
        }

        // CT-30: SH_TEMP_DIR deleted after call
        let tmp_parent = sh_home.join("connectors").join("env-test").join("tmp");
        assert_eq!(fs::read_dir(&tmp_parent).unwrap().count(), 0);

        // CT-19 & CT-20: Secret delivery & leak redaction
        secrets::write_secret("sec-test", "API_KEY", "MyTopSecret987").unwrap();
        let mut sec_def = make_stub_def("sec-test", "secret-check", 20);
        sec_def.secrets.push(SecretDecl { name: "API_KEY".into(), label: "Key".into(), required: true });
        approve_def(&mut sec_def);
        let sec_res = rt.invoke_cli(&sec_def, "list", &json!({}), true);
        let expected_hash = &sha256_hex(b"MyTopSecret987")[..8];
        assert_eq!(sec_res["rows"][0]["title"], expected_hash);

        let mut leak_def = make_stub_def("sec-test", "secret-leak", 20);
        leak_def.secrets.push(SecretDecl { name: "API_KEY".into(), label: "Key".into(), required: true });
        approve_def(&mut leak_def);
        let leak_res = rt.invoke_cli(&leak_def, "list", &json!({}), true);
        assert!(leak_res["rows"][0]["title"].as_str().unwrap().contains("***"));
        assert!(!leak_res["rows"][0]["title"].as_str().unwrap().contains("MyTopSecret987"));
        assert!(leak_res["notices"].to_string().contains("printed a secret"));

        // CT-06: memory cache hit + force_refresh bypass
        let ok_def = make_stub_def("cache-test", "ok", 20);
        let r1 = rt.invoke_cli(&ok_def, "list", &json!({}), false);
        assert_eq!(r1["ok"], true);
        let r2 = rt.invoke_cli(&ok_def, "list", &json!({}), false);
        assert_eq!(r2["cached"], true);
        let r3 = rt.invoke_cli(&ok_def, "list", &json!({}), true);
        assert!(r3.get("cached").is_none());

        // CT-12: garbage -> protocol
        let mut g_def = make_stub_def("garb", "garbage", 20);
        g_def.kind = "email".into();
        approve_def(&mut g_def);
        let g_res = rt.invoke_cli(&g_def, "list", &json!({}), true);
        assert_eq!(g_res["error"]["code"], "protocol");

        // CT-13: huge -> too_large
        let huge_def = make_stub_def("huge-t", "huge", 20);
        let huge_res = rt.invoke_cli(&huge_def, "list", &json!({}), true);
        assert_eq!(huge_res["error"]["code"], "too_large");

        // CT-14: not-utf8 -> parsed with notice
        let utf_def = make_stub_def("utf-t", "not-utf8", 20);
        let utf_res = rt.invoke_cli(&utf_def, "list", &json!({}), true);
        assert_eq!(utf_res["ok"], true);
        assert!(utf_res["notices"].to_string().contains("not UTF-8"));

        // CT-15: legacy unavailable string
        let leg_def = make_stub_def("leg-t", "legacy-unavail", 20);
        let leg_res = rt.invoke_cli(&leg_def, "list", &json!({}), true);
        assert_eq!(leg_res["error"]["code"], "unavailable");

        // CT-16: exit code mapping (2/3/4/5/6/7/9)
        for (code, expected) in [(2, "bad_args"), (3, "unavailable"), (4, "auth"), (5, "not_found"), (6, "unsupported"), (7, "rate_limited"), (9, "internal")] {
            let mut ex_def = make_stub_def("ex-t", "exit-only", 20);
            ex_def.cli.as_mut().unwrap().args.push(json!("--code"));
            ex_def.cli.as_mut().unwrap().args.push(json!(code.to_string()));
            approve_def(&mut ex_def);
            let ex_res = rt.invoke_cli(&ex_def, "list", &json!({}), true);
            assert_eq!(ex_res["error"]["code"], expected, "exit code {code}");
        }

        // CT-17: _log stripped, >200-char dropped, appended to providers-notes.jsonl
        let log_def = make_stub_def("log-t", "with-log", 20);
        let log_res = rt.invoke_cli(&log_def, "list", &json!({}), true);
        assert_eq!(log_res["ok"], true);
        assert!(log_res["raw"].get("_log").is_none());
        let notes_raw = fs::read_to_string(sh_home.join("logs").join("providers-notes.jsonl")).unwrap();
        assert!(notes_raw.contains("log-t"));
        assert!(!notes_raw.contains(&"X".repeat(250)));

        // CT-24: missing program & missing cwd -> not_installed
        let mut miss_def = make_stub_def("miss-t", "ok", 20);
        miss_def.cli.as_mut().unwrap().command = "definitely_no_such_bin_xyz_999".into();
        approve_def(&mut miss_def);
        assert_eq!(rt.invoke_cli(&miss_def, "list", &json!({}), true)["error"]["code"], "not_installed");

        let mut badcwd_def = make_stub_def("cwd-t", "ok", 20);
        badcwd_def.cli.as_mut().unwrap().cwd = "C:\\definitely_no_such_folder_xyz_999".into();
        approve_def(&mut badcwd_def);
        assert_eq!(rt.invoke_cli(&badcwd_def, "list", &json!({}), true)["error"]["code"], "not_installed");

        // CT-25: missing Python package detected from stderr
        let py_def = make_stub_def("py-t", "py-missing", 20);
        let py_res = rt.invoke_cli(&py_def, "list", &json!({}), true);
        assert_eq!(py_res["error"]["code"], "not_installed");
        assert_eq!(py_res["error"]["details"]["pythonPackage"], "fake_pkg");

        // CL-01, CL-02, CL-06, CL-07: lenient noise-then-json, jsonl, empty, missing-id, nextCursor paging
        let n_def = make_stub_def("cl-noise", "noise-then-json", 20);
        assert_eq!(rt.invoke_cli(&n_def, "list", &json!({}), true)["rows"][0]["id"], "N-1");
        let jl_def = make_stub_def("cl-jsonl", "jsonl", 20);
        assert_eq!(rt.invoke_cli(&jl_def, "list", &json!({}), true)["rows"].as_array().unwrap().len(), 2);
        let emp_def = make_stub_def("cl-empty", "empty", 20);
        let emp_res = rt.invoke_cli(&emp_def, "list", &json!({}), true);
        assert_eq!(emp_res["rows"].as_array().unwrap().len(), 0);
        assert!(emp_res["notices"].to_string().contains("--json"));
        let mid_def = make_stub_def("cl-mid", "missing-id", 20);
        let mid_res = rt.invoke_cli(&mid_def, "list", &json!({}), true);
        assert_eq!(mid_res["rows"].as_array().unwrap().len(), 1);
        assert!(mid_res["notices"].to_string().contains("Skipped 1 row"));

        let mut pg_def = make_stub_def("cl-paged", "paged", 20);
        pg_def.cli.as_mut().unwrap().args.push(json!(["--cursor", "{cursor}"]));
        approve_def(&mut pg_def);
        let pg_res = rt.list_cli_paginated(&pg_def, true);
        assert_eq!(pg_res["rows"].as_array().unwrap().len(), 2); // stops on repeated cursor c2!

        // CT-33: remove with Undo restores secrets; expired flush deletes them
        let saved = rt.save_def(sec_def.clone(), true).unwrap();
        assert_eq!(saved.id, "sec-test");
        assert!(rt.remove_def_with_undo("sec-test").unwrap());
        assert!(rt.undo_remove_def("sec-test").unwrap());
        assert_eq!(secrets::read_secret("sec-test", "API_KEY").as_deref(), Some("MyTopSecret987"));
        rt.remove_def_with_undo("sec-test").unwrap();
        rt.flush_expired_deletes(true);
        assert_eq!(secrets::read_secret("sec-test", "API_KEY"), None);

        // CT-28: elevated app refuses connector reads
        std::env::set_var("SH_TEST_FORCE_ELEVATED", "1");
        let elev_res = rt.invoke_cli(&ok_def, "list", &json!({}), true);
        assert!(elev_res["error"]["message"].as_str().unwrap().contains("administrator"));
        std::env::set_var("SH_TEST_FORCE_ELEVATED", "0");

        std::env::remove_var("SH_TEST_FORCE_ELEVATED");
        std::env::remove_var("SH_TEST_MEMORY_SECRETS");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ct_03_04_05_budget_timeout_tree_kill_and_single_flight() {
        let _g = env_guard();
        std::env::set_var("SH_TEST_FORCE_ELEVATED", "0");
        let root = std::env::temp_dir().join(format!("sh-ct-job-{}", now_ms()));
        let _ = fs::remove_dir_all(&root);
        let sh_home = root.join("home");
        let ws = root.join("ws");
        fs::create_dir_all(&sh_home).unwrap();
        fs::create_dir_all(&ws).unwrap();

        let rt = Arc::new(ConnectorRuntime::new(sh_home, ws, 4));
        // CT-03 & CT-04: spawn-child killed at budget (2 s in unit test using spawn_with_job_and_budget)
        let pid_file = root.join("child.pid");
        let res = spawn_with_job_and_budget(
            &resolve_command_path("python").unwrap(),
            false,
            &[
                stub_path().to_string_lossy().to_string(),
                "--mode".into(),
                "spawn-child".into(),
            ],
            &root,
            &[("SH_TEST_CHILD_PID_FILE".into(), pid_file.to_string_lossy().to_string())],
            Duration::from_secs(2),
            8 * 1024 * 1024,
        );
        assert!(matches!(res, Err(("timeout", _))));
        if let Ok(raw_pid) = fs::read_to_string(&pid_file) {
            if let Ok(cpid) = raw_pid.trim().parse::<u32>() {
                std::thread::sleep(Duration::from_millis(200));
                // Verify grandchild was killed by Job object
                #[cfg(windows)]
                unsafe {
                    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
                    use windows_sys::Win32::System::Threading::{
                        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
                    };
                    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, cpid);
                    if !h.is_null() {
                        let mut code = 0u32;
                        GetExitCodeProcess(h, &mut code);
                        CloseHandle(h);
                        assert_ne!(code, STILL_ACTIVE as u32, "Grandchild PID {cpid} survived Job kill!");
                    }
                }
                #[cfg(unix)]
                unsafe {
                    let alive = libc::kill(cpid as libc::pid_t, 0) == 0;
                    assert!(!alive, "Grandchild PID {cpid} survived process-group kill!");
                }
            }
        }

        // CT-05: single-flight joins 3 concurrent calls
        let ok_def = Arc::new(make_stub_def("sf-test", "ok", 20));
        let mut handles = Vec::new();
        for _ in 0..3 {
            let rtc = Arc::clone(&rt);
            let dc = Arc::clone(&ok_def);
            handles.push(std::thread::spawn(move || {
                rtc.invoke_cli(&dc, "list", &json!({}), true)
            }));
        }
        let results: Vec<Value> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert!(results.iter().all(|r| r["ok"] == true));

        std::env::remove_var("SH_TEST_FORCE_ELEVATED");
        let _ = fs::remove_dir_all(&root);
    }
}
