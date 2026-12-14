//! Multi-account Antigravity CLI profile vault & switcher.
//!
//! Credentials (`gemini:antigravity` UTF-8 JSON blobs) stay strictly in Windows Credential Manager
//! under `OmegaAgent:agy-account:<id>` (with automatic read/migration from legacy
//! `SimpleHarness:agy-account:<id>`). Only non-secret metadata (`email`, `label`, `authMethod`,
//! `fingerprint`, `lastQuota`) is persisted in `<omegaHome>/accounts.json`.

use crate::config::atomic_write_json;
use crate::secrets::{self, secret_fingerprint, RawCred};
use crate::workspace::now_epoch_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const AGY_CRED_TARGET: &str = "gemini:antigravity";
pub const AGY_CRED_USER: &str = "antigravity";
const PROFILE_CRED_PREFIX: &str = "OmegaAgent:agy-account:";
const LEGACY_PROFILE_CRED_PREFIX: &str = "SimpleHarness:agy-account:";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    pub id: String,
    pub label: String,
    pub email: String,
    pub auth_method: String,
    pub fingerprint: String,
    pub created_at: u64,
    pub last_used_at: u64,
    #[serde(default)]
    pub last_quota: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AccountsStore {
    #[serde(default)]
    pub active_id: Option<String>,
    #[serde(default)]
    pub profiles: Vec<AccountProfile>,
}

#[derive(Debug, Clone)]
pub struct ActiveCredInfo {
    pub email: String,
    pub auth_method: String,
    pub fingerprint: String,
    pub user_name: String,
}

fn accounts_path(sh_home: &Path) -> PathBuf {
    sh_home.join("accounts.json")
}

pub fn profile_cred_target(id: &str) -> String {
    format!("{PROFILE_CRED_PREFIX}{id}")
}

fn legacy_profile_cred_target(id: &str) -> String {
    format!("{LEGACY_PROFILE_CRED_PREFIX}{id}")
}

/// Read a saved profile credential from Windows Credential Manager, transparently
/// migrating legacy `SimpleHarness:agy-account:<id>` entries on first access.
fn read_profile_cred(id: &str) -> Option<RawCred> {
    let target = profile_cred_target(id);
    if let Some(raw) = secrets::read_raw_cred(&target) {
        return Some(raw);
    }
    let legacy = legacy_profile_cred_target(id);
    if let Some(raw) = secrets::read_raw_cred(&legacy) {
        let user = if raw.user_name.trim().is_empty() {
            AGY_CRED_USER
        } else {
            raw.user_name.as_str()
        };
        let _ = secrets::write_raw_cred(&target, user, &raw.bytes);
        return Some(raw);
    }
    None
}

fn delete_profile_cred(id: &str) {
    secrets::delete_raw_cred(&profile_cred_target(id));
    secrets::delete_raw_cred(&legacy_profile_cred_target(id));
}

pub fn load_accounts_store(sh_home: &Path) -> AccountsStore {
    let p = accounts_path(sh_home);
    let Ok(raw) = fs::read_to_string(&p) else {
        return AccountsStore::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_accounts_store(sh_home: &Path, store: &AccountsStore) -> Result<(), String> {
    let v = serde_json::to_value(store).map_err(|e| format!("serialize accounts: {e}"))?;
    atomic_write_json(&accounts_path(sh_home), &v)
}

/// Extract non-secret metadata from a raw `gemini:antigravity` credential blob.
pub fn inspect_raw_cred(raw: &RawCred) -> Option<ActiveCredInfo> {
    let text = std::str::from_utf8(&raw.bytes).ok()?;
    let v: Value = serde_json::from_str(text).ok()?;
    let email = v
        .get("id_token_email")
        .or_else(|| v.get("email"))
        .and_then(|s| s.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_default();
    let auth_method = v
        .get("auth_method")
        .and_then(|s| s.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "oauth-personal".to_string());
    let has_token = v
        .get("token")
        .map(|t| !t.is_null() && t.as_str().map(|s| !s.is_empty()).unwrap_or(true))
        .unwrap_or(false);
    if email.is_empty() && !has_token {
        return None;
    }
    Some(ActiveCredInfo {
        email: if email.is_empty() {
            "antigravity-user".to_string()
        } else {
            email
        },
        auth_method,
        fingerprint: secret_fingerprint(text),
        user_name: if raw.user_name.trim().is_empty() {
            AGY_CRED_USER.to_string()
        } else {
            raw.user_name.clone()
        },
    })
}

pub fn inspect_active_cred(cred_target: &str) -> Option<ActiveCredInfo> {
    let raw = secrets::read_raw_cred(cred_target)?;
    inspect_raw_cred(&raw)
}

fn slugify_id(email: &str, existing: &[AccountProfile]) -> String {
    let base_raw = email.split('@').next().unwrap_or("account");
    let mut base: String = base_raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    base = base.trim_matches('-').to_string();
    if base.is_empty() {
        base = "account".to_string();
    }
    if !existing.iter().any(|p| p.id == base) {
        return base;
    }
    let mut idx = 2usize;
    loop {
        let candidate = format!("{base}-{idx}");
        if !existing.iter().any(|p| p.id == candidate) {
            return candidate;
        }
        idx += 1;
    }
}

fn default_label(email: &str, existing: &[AccountProfile]) -> String {
    let local = email.split('@').next().unwrap_or("").trim();
    if !local.is_empty() {
        local.to_string()
    } else {
        format!("Account {}", existing.len() + 1)
    }
}

fn capture_cred_into_store(
    store: &mut AccountsStore,
    raw: &RawCred,
    info: &ActiveCredInfo,
    preferred_label: Option<&str>,
) -> Result<(String, bool), String> {
    let now = now_epoch_ms();
    let label_override = preferred_label
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    // Match by email + auth_method first, else fingerprint
    let matched_idx = store
        .profiles
        .iter()
        .position(|p| {
            p.email.eq_ignore_ascii_case(&info.email) && p.auth_method == info.auth_method
        })
        .or_else(|| {
            store
                .profiles
                .iter()
                .position(|p| p.fingerprint == info.fingerprint)
        });

    if let Some(idx) = matched_idx {
        let id = store.profiles[idx].id.clone();
        let target = profile_cred_target(&id);
        let cred_missing = read_profile_cred(&id).is_none();
        let fp_changed = store.profiles[idx].fingerprint != info.fingerprint;
        let mut dirty = false;

        if fp_changed || cred_missing {
            secrets::write_raw_cred(&target, &info.user_name, &raw.bytes)?;
            store.profiles[idx].fingerprint = info.fingerprint.clone();
            dirty = true;
        }
        if let Some(lbl) = label_override {
            if store.profiles[idx].label != lbl {
                store.profiles[idx].label = lbl.to_string();
                dirty = true;
            }
        }
        if store.active_id.as_deref() != Some(id.as_str()) {
            store.active_id = Some(id.clone());
            store.profiles[idx].last_used_at = now;
            dirty = true;
        }
        return Ok((id, dirty));
    }

    let id = slugify_id(&info.email, &store.profiles);
    let label = label_override
        .map(String::from)
        .unwrap_or_else(|| default_label(&info.email, &store.profiles));
    secrets::write_raw_cred(&profile_cred_target(&id), &info.user_name, &raw.bytes)?;
    store.profiles.push(AccountProfile {
        id: id.clone(),
        label,
        email: info.email.clone(),
        auth_method: info.auth_method.clone(),
        fingerprint: info.fingerprint.clone(),
        created_at: now,
        last_used_at: now,
        last_quota: None,
    });
    store.active_id = Some(id.clone());
    Ok((id, true))
}

pub fn build_status_value(store: &AccountsStore, active_info: Option<&ActiveCredInfo>) -> Value {
    let active_id = store.active_id.as_deref();
    let active_profile = active_id.and_then(|aid| store.profiles.iter().find(|p| p.id == aid));
    let active_email = active_info
        .map(|i| i.email.clone())
        .or_else(|| active_profile.map(|p| p.email.clone()));
    let active_label = active_profile.map(|p| p.label.clone());
    let active_auth = active_info
        .map(|i| i.auth_method.clone())
        .or_else(|| active_profile.map(|p| p.auth_method.clone()));

    let profiles: Vec<Value> = store
        .profiles
        .iter()
        .map(|p| {
            let has_cred = read_profile_cred(&p.id).is_some();
            json!({
                "id": p.id,
                "label": p.label,
                "email": p.email,
                "authMethod": p.auth_method,
                "fingerprint": p.fingerprint,
                "createdAt": p.created_at,
                "lastUsedAt": p.last_used_at,
                "lastQuota": p.last_quota,
                "active": active_id == Some(p.id.as_str()),
                "hasCredential": has_cred
            })
        })
        .collect();

    json!({
        "signedIn": active_info.is_some(),
        "activeId": store.active_id,
        "activeEmail": active_email,
        "activeLabel": active_label,
        "activeAuthMethod": active_auth,
        "profiles": profiles
    })
}

/// Reconcile `<shHome>/accounts.json` against the active credential in Windows Credential Manager.
pub fn reconcile_accounts_with(sh_home: &Path, cred_target: &str) -> Value {
    let (status, _) = reconcile_accounts_guarded_with(sh_home, cred_target);
    status
}

/// Reconcile `<shHome>/accounts.json` against Windows Credential Manager without silently
/// adopting an external overwrite to a different *already-known* profile.
/// Returns `(status, Option<conflict_payload>)`.
pub fn reconcile_accounts_guarded_with(sh_home: &Path, cred_target: &str) -> (Value, Option<Value>) {
    let mut store = load_accounts_store(sh_home);
    let raw_opt = secrets::read_raw_cred(cred_target);
    let info_opt = raw_opt.as_ref().and_then(inspect_raw_cred);

    if let (Some(_raw), Some(info)) = (&raw_opt, &info_opt) {
        if let Some(prev_id) = store.active_id.clone() {
            let matched_idx = store
                .profiles
                .iter()
                .position(|p| {
                    p.email.eq_ignore_ascii_case(&info.email) && p.auth_method == info.auth_method
                })
                .or_else(|| {
                    store
                        .profiles
                        .iter()
                        .position(|p| p.fingerprint == info.fingerprint)
                });
            if let Some(idx) = matched_idx {
                let ext_id = store.profiles[idx].id.clone();
                if ext_id != prev_id {
                    if let Some(prev_prof) = store.profiles.iter().find(|p| p.id == prev_id) {
                        let ext_prof = &store.profiles[idx];
                        let conflict = json!({
                            "previousId": prev_prof.id,
                            "previousEmail": prev_prof.email,
                            "previousLabel": prev_prof.label,
                            "externalId": ext_prof.id,
                            "externalEmail": ext_prof.email,
                            "externalLabel": ext_prof.label
                        });
                        let prev_info = ActiveCredInfo {
                            email: prev_prof.email.clone(),
                            auth_method: prev_prof.auth_method.clone(),
                            fingerprint: prev_prof.fingerprint.clone(),
                            user_name: AGY_CRED_USER.to_string(),
                        };
                        return (build_status_value(&store, Some(&prev_info)), Some(conflict));
                    }
                }
            }
        }
    }

    let mut dirty = false;
    if let (Some(raw), Some(info)) = (&raw_opt, &info_opt) {
        if let Ok((_, changed)) = capture_cred_into_store(&mut store, raw, info, None) {
            if changed {
                dirty = true;
            }
        }
    } else if store.active_id.is_some() {
        store.active_id = None;
        dirty = true;
    }

    if dirty {
        let _ = save_accounts_store(sh_home, &store);
    }

    (build_status_value(&store, info_opt.as_ref()), None)
}

pub fn reconcile_accounts(sh_home: &Path) -> Value {
    reconcile_accounts_with(sh_home, AGY_CRED_TARGET)
}

pub fn reconcile_accounts_guarded(sh_home: &Path) -> (Value, Option<Value>) {
    reconcile_accounts_guarded_with(sh_home, AGY_CRED_TARGET)
}

/// Resolve an external credential conflict by either restoring `activeId` to `cred_target`
/// (`action == "restore"`) or keeping the external credential as active (`action == "keep"`).
pub fn resolve_account_conflict_with(
    sh_home: &Path,
    cred_target: &str,
    action: &str,
    external_id: Option<&str>,
) -> Result<Value, String> {
    let mut store = load_accounts_store(sh_home);
    match action {
        "restore" => {
            let active_id = store
                .active_id
                .clone()
                .ok_or_else(|| "No active account profile to restore.".to_string())?;
            let saved = read_profile_cred(&active_id).ok_or_else(|| {
                "Saved credentials for the active profile are missing.".to_string()
            })?;
            let info = inspect_raw_cred(&saved)
                .ok_or_else(|| "Saved profile credential is invalid.".to_string())?;
            let user_name = if saved.user_name.trim().is_empty() {
                AGY_CRED_USER
            } else {
                saved.user_name.as_str()
            };
            secrets::write_raw_cred(cred_target, user_name, &saved.bytes)?;
            if let Some(p) = store.profiles.iter_mut().find(|p| p.id == active_id) {
                p.last_used_at = now_epoch_ms();
                p.fingerprint = info.fingerprint.clone();
            }
            save_accounts_store(sh_home, &store)?;
            Ok(build_status_value(&store, Some(&info)))
        }
        "keep" => {
            if let Some(ext_id) = external_id.filter(|s| !s.is_empty()) {
                if let Some(prof) = store.profiles.iter_mut().find(|p| p.id == ext_id) {
                    prof.last_used_at = now_epoch_ms();
                    store.active_id = Some(ext_id.to_string());
                    save_accounts_store(sh_home, &store)?;
                    let info = inspect_active_cred(cred_target);
                    return Ok(build_status_value(&store, info.as_ref()));
                }
            }
            let raw = secrets::read_raw_cred(cred_target)
                .ok_or_else(|| "No active Antigravity login found.".to_string())?;
            let info = inspect_raw_cred(&raw)
                .ok_or_else(|| "Active Antigravity credential could not be parsed.".to_string())?;
            capture_cred_into_store(&mut store, &raw, &info, None)?;
            save_accounts_store(sh_home, &store)?;
            Ok(build_status_value(&store, Some(&info)))
        }
        _ => Err(format!("Unknown conflict resolution action: {action}")),
    }
}

/// Save/update the currently active credential with an optional friendly label.
pub fn save_current_account_with(
    sh_home: &Path,
    cred_target: &str,
    label: Option<&str>,
) -> Result<Value, String> {
    let raw = secrets::read_raw_cred(cred_target)
        .ok_or_else(|| "No active Antigravity login found. Sign in first.".to_string())?;
    let info = inspect_raw_cred(&raw)
        .ok_or_else(|| "Active Antigravity credential could not be parsed.".to_string())?;

    let mut store = load_accounts_store(sh_home);
    capture_cred_into_store(&mut store, &raw, &info, label)?;
    save_accounts_store(sh_home, &store)?;
    Ok(build_status_value(&store, Some(&info)))
}

/// Switch the active `gemini:antigravity` credential to another saved profile.
pub fn switch_account_with(
    sh_home: &Path,
    cred_target: &str,
    id: &str,
    has_running_turns: bool,
) -> Result<Value, String> {
    if has_running_turns {
        return Err(
            "Wait for running turns to finish or stop them before switching accounts.".into(),
        );
    }

    let mut store = load_accounts_store(sh_home);
    let target_idx = store
        .profiles
        .iter()
        .position(|p| p.id == id)
        .ok_or_else(|| format!("Account profile '{id}' not found."))?;

    let target_cred = read_profile_cred(id).ok_or_else(|| {
        "Saved credentials for this profile are missing. Sign in again to restore it.".to_string()
    })?;
    let target_info = inspect_raw_cred(&target_cred)
        .ok_or_else(|| "Saved profile credential is invalid.".to_string())?;

    // Preserve any refreshed token on the outgoing active login before swapping.
    if let Some(cur_raw) = secrets::read_raw_cred(cred_target) {
        if let Some(cur_info) = inspect_raw_cred(&cur_raw) {
            let _ = capture_cred_into_store(&mut store, &cur_raw, &cur_info, None);
        }
    }

    let user_name = if target_cred.user_name.trim().is_empty() {
        AGY_CRED_USER
    } else {
        target_cred.user_name.as_str()
    };
    secrets::write_raw_cred(cred_target, user_name, &target_cred.bytes)?;

    store.active_id = Some(id.to_string());
    store.profiles[target_idx].last_used_at = now_epoch_ms();
    store.profiles[target_idx].fingerprint = target_info.fingerprint.clone();
    save_accounts_store(sh_home, &store)?;

    Ok(build_status_value(&store, Some(&target_info)))
}

pub fn rename_account_with(
    sh_home: &Path,
    cred_target: &str,
    id: &str,
    label: &str,
) -> Result<Value, String> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return Err("Profile label cannot be empty.".into());
    }
    let mut store = load_accounts_store(sh_home);
    let Some(prof) = store.profiles.iter_mut().find(|p| p.id == id) else {
        return Err(format!("Account profile '{id}' not found."));
    };
    prof.label = trimmed.chars().take(64).collect();
    save_accounts_store(sh_home, &store)?;
    let active_info = inspect_active_cred(cred_target);
    Ok(build_status_value(&store, active_info.as_ref()))
}

pub fn remove_account_with(
    sh_home: &Path,
    cred_target: &str,
    id: &str,
    has_running_turns: bool,
    sign_out_if_active: bool,
) -> Result<(Value, bool), String> {
    let mut store = load_accounts_store(sh_home);
    let Some(pos) = store.profiles.iter().position(|p| p.id == id) else {
        return Err(format!("Account profile '{id}' not found."));
    };

    let was_active = store.active_id.as_deref() == Some(id);
    if was_active && sign_out_if_active && has_running_turns {
        return Err(
            "Wait for running turns to finish or stop them before signing out.".into(),
        );
    }

    store.profiles.remove(pos);
    delete_profile_cred(id);

    let mut signed_out = false;
    if was_active {
        store.active_id = None;
        if sign_out_if_active {
            secrets::delete_raw_cred(cred_target);
            signed_out = true;
        }
    }
    save_accounts_store(sh_home, &store)?;
    let active_info = inspect_active_cred(cred_target);
    Ok((build_status_value(&store, active_info.as_ref()), signed_out))
}

pub fn sign_out_with(
    sh_home: &Path,
    cred_target: &str,
    has_running_turns: bool,
) -> Result<Value, String> {
    if has_running_turns {
        return Err("Wait for running turns to finish or stop them before signing out.".into());
    }

    let mut store = load_accounts_store(sh_home);
    // Snapshot active credential to its profile first so switching back stays effortless
    // unless the user explicitly removes the profile.
    if let Some(cur_raw) = secrets::read_raw_cred(cred_target) {
        if let Some(cur_info) = inspect_raw_cred(&cur_raw) {
            let _ = capture_cred_into_store(&mut store, &cur_raw, &cur_info, None);
        }
    }

    secrets::delete_raw_cred(cred_target);
    store.active_id = None;
    save_accounts_store(sh_home, &store)?;
    Ok(build_status_value(&store, None))
}

pub fn update_active_profile_quota(sh_home: &Path, cred_target: &str, quota_payload: &Value) {
    if !quota_payload
        .get("available")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return;
    }
    let Some(info) = inspect_active_cred(cred_target) else {
        return;
    };
    let mut store = load_accounts_store(sh_home);
    if let Some(prof) = store
        .profiles
        .iter_mut()
        .find(|p| p.email.eq_ignore_ascii_case(&info.email) && p.auth_method == info.auth_method)
    {
        prof.last_quota = Some(json!({
            "summary": quota_payload.get("summary").cloned().unwrap_or(Value::Null),
            "minPercentRemaining": quota_payload.get("minPercentRemaining").cloned().unwrap_or(json!(100)),
            "low": quota_payload.get("low").cloned().unwrap_or(json!(false)),
            "entries": quota_payload.get("entries").cloned().unwrap_or_else(|| json!([])),
            "fetchedAt": quota_payload.get("fetchedAt").cloned().unwrap_or_else(|| json!(now_epoch_ms()))
        }));
        let _ = save_accounts_store(sh_home, &store);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_cred(email: &str, token: &str) -> RawCred {
        let body = json!({
            "auth_method": "oauth-personal",
            "id_token_email": email,
            "token": token,
            "writer_id": "test-writer"
        });
        RawCred {
            user_name: AGY_CRED_USER.to_string(),
            bytes: serde_json::to_vec(&body).unwrap(),
        }
    }

    #[test]
    fn acc_profiles_reconcile_switch_rename_signout_and_no_secret_leak() {
        std::env::set_var("SH_TEST_MEMORY_SECRETS", "1");
        let nonce = now_epoch_ms();
        let home = std::env::temp_dir().join(format!("sh-acc-{nonce}"));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let target = format!("test:gemini:antigravity:{nonce}");

        // 1. Seed active credential A and reconcile -> auto-captured
        let cred_a = fake_cred("alice@example.com", "SECRET_TOKEN_ALICE_111");
        secrets::write_raw_cred(&target, &cred_a.user_name, &cred_a.bytes).unwrap();
        let st1 = reconcile_accounts_with(&home, &target);
        assert_eq!(st1["signedIn"], true);
        assert_eq!(st1["activeEmail"], "alice@example.com");
        assert_eq!(st1["profiles"].as_array().unwrap().len(), 1);
        let id_a = st1["activeId"].as_str().unwrap().to_string();

        // 2. Simulate external login to B, reconcile -> captured as second profile
        let cred_b = fake_cred("bob@example.com", "SECRET_TOKEN_BOB_222");
        secrets::write_raw_cred(&target, &cred_b.user_name, &cred_b.bytes).unwrap();
        let st2 = reconcile_accounts_with(&home, &target);
        assert_eq!(st2["activeEmail"], "bob@example.com");
        assert_eq!(st2["profiles"].as_array().unwrap().len(), 2);
        let id_b = st2["activeId"].as_str().unwrap().to_string();
        assert_ne!(id_a, id_b);

        // 3. Blocked switch while turn is running
        assert!(switch_account_with(&home, &target, &id_a, true).is_err());

        // 4. Refresh B's token in active slot, then switch back to A -> B's refreshed token preserved
        let cred_b_refreshed = fake_cred("bob@example.com", "SECRET_TOKEN_BOB_REFRESHED");
        secrets::write_raw_cred(&target, &cred_b_refreshed.user_name, &cred_b_refreshed.bytes)
            .unwrap();
        let st3 = switch_account_with(&home, &target, &id_a, false).unwrap();
        assert_eq!(st3["activeEmail"], "alice@example.com");
        let active_now = secrets::read_raw_cred(&target).unwrap();
        assert_eq!(active_now.bytes, cred_a.bytes);
        let saved_b = secrets::read_raw_cred(&profile_cred_target(&id_b)).unwrap();
        assert_eq!(saved_b.bytes, cred_b_refreshed.bytes);

        // 5. Rename profile A
        let st4 = rename_account_with(&home, &target, &id_a, "Personal").unwrap();
        assert_eq!(st4["activeLabel"], "Personal");

        // 6. Verify accounts.json & status payload NEVER contain secret tokens
        let disk_text = fs::read_to_string(home.join("accounts.json")).unwrap();
        assert!(!disk_text.contains("SECRET_TOKEN_ALICE"));
        assert!(!disk_text.contains("SECRET_TOKEN_BOB"));
        let st4_text = serde_json::to_string(&st4).unwrap();
        assert!(!st4_text.contains("SECRET_TOKEN_"));

        // 7. Sign out clears active slot while retaining saved profiles
        let st5 = sign_out_with(&home, &target, false).unwrap();
        assert_eq!(st5["signedIn"], false);
        assert!(secrets::read_raw_cred(&target).is_none());
        assert_eq!(st5["profiles"].as_array().unwrap().len(), 2);

        // 8. Remove profile B
        let (st6, _) = remove_account_with(&home, &target, &id_b, false, false).unwrap();
        assert_eq!(st6["profiles"].as_array().unwrap().len(), 1);
        assert!(secrets::read_raw_cred(&profile_cred_target(&id_b)).is_none());

        // Cleanup
        secrets::delete_raw_cred(&profile_cred_target(&id_a));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn acc_guarded_reconcile_detects_external_overwrite_and_resolves() {
        std::env::set_var("SH_TEST_MEMORY_SECRETS", "1");
        let nonce = now_epoch_ms() + 1;
        let home = std::env::temp_dir().join(format!("sh-acc-guard-{nonce}"));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let target = format!("test:gemini:antigravity:guard:{nonce}");

        let cred_a = fake_cred("guard-alice@example.com", "TOK_A");
        let cred_b = fake_cred("guard-bob@example.com", "TOK_B");

        // Register A then B (B becomes active)
        secrets::write_raw_cred(&target, &cred_a.user_name, &cred_a.bytes).unwrap();
        let st_a = reconcile_accounts_with(&home, &target);
        let id_a = st_a["activeId"].as_str().unwrap().to_string();

        secrets::write_raw_cred(&target, &cred_b.user_name, &cred_b.bytes).unwrap();
        let st_b = reconcile_accounts_with(&home, &target);
        let id_b = st_b["activeId"].as_str().unwrap().to_string();

        // Simulate external agy.exe overwriting active slot back to known profile A
        secrets::write_raw_cred(&target, &cred_a.user_name, &cred_a.bytes).unwrap();
        let (guarded_st, conflict) = reconcile_accounts_guarded_with(&home, &target);
        assert_eq!(guarded_st["activeId"], id_b, "must not silently flip activeId");
        let c = conflict.expect("must emit conflict payload");
        assert_eq!(c["previousId"], id_b);
        assert_eq!(c["externalId"], id_a);

        // Resolve with "restore" -> restores B back into active slot
        let restored = resolve_account_conflict_with(&home, &target, "restore", Some(&id_a)).unwrap();
        assert_eq!(restored["activeId"], id_b);
        assert_eq!(secrets::read_raw_cred(&target).unwrap().bytes, cred_b.bytes);

        // Overwrite again, then resolve with "keep" -> adopts A
        secrets::write_raw_cred(&target, &cred_a.user_name, &cred_a.bytes).unwrap();
        let kept = resolve_account_conflict_with(&home, &target, "keep", Some(&id_a)).unwrap();
        assert_eq!(kept["activeId"], id_a);

        secrets::delete_raw_cred(&profile_cred_target(&id_a));
        secrets::delete_raw_cred(&profile_cred_target(&id_b));
        let _ = fs::remove_dir_all(&home);
    }
}
