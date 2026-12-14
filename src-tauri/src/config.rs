use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn user_home() -> PathBuf {
    if let Ok(p) = std::env::var("USERPROFILE") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Ok(p) = std::env::var("HOME") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    PathBuf::from(".")
}

/// Recursively copy a legacy state directory (non-destructive one-time migration).
fn copy_dir_recursive(src: &Path, dst: &Path) {
    let Ok(rd) = fs::read_dir(src) else {
        return;
    };
    let _ = fs::create_dir_all(dst);
    for ent in rd.flatten() {
        let sp = ent.path();
        let dp = dst.join(ent.file_name());
        if sp.is_dir() {
            copy_dir_recursive(&sp, &dp);
        } else if sp.is_file() && !dp.exists() {
            let _ = fs::copy(&sp, &dp);
        }
    }
}

/// `<omegaHome>` = `%OMEGA_HOME%` else `%SH_HOME%` else `~\.omega` (auto-migrating from `~\.simple-harness` once).
pub fn sh_home() -> PathBuf {
    for var in ["OMEGA_HOME", "SH_HOME"] {
        if let Ok(p) = std::env::var(var) {
            let trimmed = p.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    let home = user_home();
    let omega_dir = home.join(".omega");
    let legacy_dir = home.join(".simple-harness");
    if !omega_dir.exists() && legacy_dir.is_dir() {
        copy_dir_recursive(&legacy_dir, &omega_dir);
    }
    omega_dir
}

/// Antigravity CLI home = `%AGY_HOME%` else `%GEMINI_DIR%` else `~\.gemini`
pub fn agy_home() -> PathBuf {
    for var in ["AGY_HOME", "GEMINI_DIR"] {
        if let Ok(p) = std::env::var(var) {
            let trimmed = p.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    user_home().join(".gemini")
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return user_home();
    }
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        return user_home().join(rest);
    }
    PathBuf::from(trimmed)
}

pub fn default_workspace_root() -> PathBuf {
    user_home().join("OmegaAgent-home").join("Default")
}

pub fn default_config() -> Value {
    let home = user_home().to_string_lossy().to_string();
    let skills_dir = agy_home().join("skills").to_string_lossy().to_string();
    let def_ws = default_workspace_root().to_string_lossy().to_string();

    json!({
        "agyPath": "agy",
        "pythonExe": "",
        "skillsDir": skills_dir,
        "defaultCwd": home,
        "connectorConcurrency": 4,
        "maxConcurrent": 4,
        "sessionListLimit": 150,
        "repoRoots": [home],
        "policies": {
            "allow-all": ["--dangerously-skip-permissions"],
            "scoped": [],
            "read-only": ["--mode", "plan", "--sandbox"]
        },
        "defaultPolicy": "allow-all",
        "encourageParallelTools": true,
        "models": ["", "auto"],
        "modelDiscovery": true,
        "defaultWorkspaceRoot": def_ws,
        "updateUrl": "",
        "sessionHideClients": ["omega-probe", "harness-probe", "probe"],
        "sessionHideNames": [
            "(?i)reply with (exactly|just)",
            "(?i)e2e test",
            "(?i)\\bprobe\\b"
        ],
        "sessionHideCwds": [
            "(?i)omega-scratch",
            "(?i)harness-scratch",
            "(?i)harness-[a-z-]*probe",
            "(?i)\\\\\\.omega\\\\",
            "(?i)\\\\\\.simple-harness\\\\"
        ]
    })
}

pub fn default_global_state() -> Value {
    json!({
        "meta": {},
        "contexts": {},
        "autoRead": false,
        "theme": "classic",
        "viewDefaults": {
            "toolCalls": true,
            "skillLoads": true,
            "subAgents": true,
            "notifications": true,
            "sessionEvents": false,
            "compactTools": false
        },
        "ribbonCollapsed": false,
        "zoom": 1.0,
        "density": "comfortable",
        "animations": "on",
        "ribbonMode": "full",
        "instructions": {
            "global": {
                "standing": "",
                "startup": ""
            },
            "categories": {}
        },
        "folderPresets": [],
        "presetsSeeded": false,
        "newSessionFolder": "",
        "doctorAuto": true,
        "lastUpdateCheck": 0,
        "engineRule": true,
        "recoverNetErrors": true,
        "askEnabled": true,
        "askTimeoutMin": 30,
        "acpDefault": true,
        "acpCap": 8,
        "askNumbering": "1.",
        "historyLoad": "6",
        "cacheCompact": "ask",
        "cacheCompactK": 200,
        "hintsOn": true,
        "hintsSeen": [],
        "hintSessions": 0,
        "workTypes": [],
        "workTypeState": {},
        "workWatch": {},
        "workSeen": {},
        "workFails": {},
        "myItems": { "pinned": [], "connectors": [] },
        "ctxEdits": {},
        "filterDefaults": {},
        "pinnedSessions": [],
        "composerH": 0,
        "termChatLines": 0,
        "relayNotify": "inbox",
        "notify": {
            "question": true,
            "failed": true,
            "finished": true,
            "workItems": true,
            "workFlash": false
        },
        "startHereHidden": false,
        "startHereSeen": false,
        "uiMode": "simple",
        "uiModeWizard": "",
        "profileExtras": {
            "triageLabels": ["Done", "Not mine", "No action needed", "Ignore"],
            "reportIssueUrl": "",
            "profileName": ""
        },
        "whatsNewSeen": ""
    })
}

pub fn default_workspace_state() -> Value {
    json!({
        "tabs": [],
        "active": null,
        "schedules": [],
        "chains": [],
        "drafts": {},
        "widths": { "left": 300, "right": 480 },
        "collapsed": {},
        "leftRail": false,
        "rightCollapsed": true,
        "maxPrev": null,
        "tabView": {},
        "repoHidden": [],
        "bells": {},
        "leftMode": "sessions",
        "terminals": [],
        "intervals": {},
        "newSessionCwd": ""
    })
}

/// Atomic write (tmp file in same dir + rename) so partial writes never corrupt state.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("state.json");
    let tmp = path.with_file_name(format!(".{file_name}.{pid}.{stamp}.tmp"));
    fs::write(&tmp, bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let src_w: Vec<u16> = tmp
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let dst_w: Vec<u16> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let ok = unsafe {
            MoveFileExW(
                src_w.as_ptr(),
                dst_w.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok != 0 {
            return Ok(());
        }
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("rename {} -> {}: {e}", tmp.display(), path.display()));
    }
    Ok(())
}

pub fn atomic_write_json(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| format!("serialize json: {e}"))?;
    atomic_write_bytes(path, text.as_bytes())
}

/// Load `config.json`, overlay defaults, and write back newly added default keys.
/// Never overwrites unreadable JSON (03 §8.1).
pub fn load_config_at(home: &Path) -> Value {
    let mut base = default_config();
    let path = home.join("config.json");
    if !path.exists() {
        let _ = atomic_write_json(&path, &base);
        return base;
    }
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(_) => return base,
    };
    let parsed: Value = match serde_json::from_str::<Value>(&raw) {
        Ok(v) if v.is_object() => v,
        _ => return base, // never overwrite unreadable JSON
    };

    let mut added_missing = false;
    let mut merged = parsed.as_object().cloned().unwrap_or_default();
    if let Some(def_map) = base.as_object_mut() {
        for (k, v) in def_map.iter() {
            if !merged.contains_key(k) {
                merged.insert(k.clone(), v.clone());
                added_missing = true;
            }
        }
    }
    let result = Value::Object(merged);
    if added_missing {
        let _ = atomic_write_json(&path, &result);
    }
    result
}

pub fn load_global_at(home: &Path) -> Value {
    let mut def = default_global_state();
    let path = home.join("global.json");
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(_) => return def,
    };
    let parsed: Value = match serde_json::from_str::<Value>(&raw) {
        Ok(v) if v.is_object() => v,
        _ => return def,
    };
    if let (Some(def_map), Some(user_map)) = (def.as_object_mut(), parsed.as_object()) {
        for (k, v) in user_map {
            def_map.insert(k.clone(), v.clone());
        }
    }
    def
}

pub fn save_global_at(home: &Path, state: &Value) -> Result<(), String> {
    if !state.is_object() {
        return Err("global state must be a JSON object".into());
    }
    atomic_write_json(&home.join("global.json"), state)
}

pub fn load_workspace_at(ws: &Path) -> Value {
    let mut def = default_workspace_state();
    let primary = ws.join(".omega").join("workspace.json");
    let legacy = ws.join(".simple-harness").join("workspace.json");
    let path = if primary.is_file() { primary } else { legacy };
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(_) => return def,
    };
    let parsed: Value = match serde_json::from_str::<Value>(&raw) {
        Ok(v) if v.is_object() => v,
        _ => return def,
    };
    if let (Some(def_map), Some(user_map)) = (def.as_object_mut(), parsed.as_object()) {
        for (k, v) in user_map {
            def_map.insert(k.clone(), v.clone());
        }
    }
    def
}

/// Saves `<ws>\.omega\workspace.json`.
/// Per 03 §12 #24: if the workspace folder was deleted, refuses without re-creating it and returns `Ok(false)`.
pub fn save_workspace_at(ws: &Path, state: &Value) -> Result<bool, String> {
    if !ws.is_dir() {
        return Ok(false);
    }
    if !state.is_object() {
        return Err("workspace state must be a JSON object".into());
    }
    let path = ws.join(".omega").join("workspace.json");
    atomic_write_json(&path, state)?;
    Ok(true)
}

/// Validates and writes allowed `set_config` keys (03 §3.3, §8.2).
pub fn apply_set_config(home: &Path, values: &Map<String, Value>) -> Result<Value, String> {
    let mut cfg = load_config_at(home);
    let policies = cfg
        .get("policies")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let allowed = ["repoRoots", "updateUrl", "pythonExe", "defaultPolicy", "agyPath"];
    for key in values.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("config key not editable via set_config: {key}"));
        }
    }

    let obj = cfg.as_object_mut().ok_or("invalid config object")?;
    if let Some(roots) = values.get("repoRoots") {
        let arr = roots.as_array().ok_or("repoRoots must be an array of strings")?;
        if !arr.iter().all(|v| v.is_string()) {
            return Err("repoRoots must contain strings only".into());
        }
        obj.insert("repoRoots".into(), roots.clone());
    }
    if let Some(url) = values.get("updateUrl") {
        let s = url.as_str().ok_or("updateUrl must be a string")?.trim();
        if !s.is_empty() && !s.starts_with("https://") {
            return Err("updateUrl must be empty or an https:// URL".into());
        }
        obj.insert("updateUrl".into(), Value::String(s.to_string()));
    }
    if let Some(py) = values.get("pythonExe") {
        let s = py.as_str().ok_or("pythonExe must be a string")?.trim();
        if !s.is_empty() && !Path::new(s).is_file() {
            return Err(format!("pythonExe does not exist: {s}"));
        }
        obj.insert("pythonExe".into(), Value::String(s.to_string()));
    }
    if let Some(agy) = values.get("agyPath") {
        let s = agy.as_str().ok_or("agyPath must be a string")?.trim();
        if s.is_empty() {
            obj.insert("agyPath".into(), Value::String("agy".to_string()));
        } else {
            obj.insert("agyPath".into(), Value::String(s.to_string()));
        }
    }
    if let Some(pol) = values.get("defaultPolicy") {
        let s = pol.as_str().ok_or("defaultPolicy must be a string")?;
        if !policies.contains_key(s) {
            return Err(format!("defaultPolicy must be a configured policy key: {s}"));
        }
        obj.insert("defaultPolicy".into(), Value::String(s.to_string()));
    }

    atomic_write_json(&home.join("config.json"), &cfg)?;
    Ok(json!({ "saved": true, "restart": true }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("sh-test-{tag}-{}", Uuid::new_v4()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn prd_09_config_overlays_defaults_and_writes_missing_keys() {
        let dir = temp_dir("cfg-merge");
        fs::write(dir.join("config.json"), r#"{"maxConcurrent": 6}"#).unwrap();
        let cfg = load_config_at(&dir);
        assert_eq!(cfg["maxConcurrent"], 6);
        assert_eq!(cfg["agyPath"], "agy");
        assert_eq!(cfg["connectorConcurrency"], 4);

        let disk: Value = serde_json::from_str(&fs::read_to_string(dir.join("config.json")).unwrap()).unwrap();
        assert_eq!(disk["agyPath"], "agy");
        assert_eq!(disk["maxConcurrent"], 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prd_09_unreadable_config_is_never_overwritten() {
        let dir = temp_dir("cfg-corrupt");
        let corrupt = "{ not valid json";
        fs::write(dir.join("config.json"), corrupt).unwrap();
        let cfg = load_config_at(&dir);
        assert_eq!(cfg["agyPath"], "agy");
        assert_eq!(fs::read_to_string(dir.join("config.json")).unwrap(), corrupt);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleted_workspace_is_not_recreated_by_save_workspace() {
        let dir = temp_dir("ws-deleted");
        fs::remove_dir_all(&dir).unwrap();
        let ok = save_workspace_at(&dir, &json!({"active": null})).unwrap();
        assert!(!ok);
        assert!(!dir.exists());
    }
}
