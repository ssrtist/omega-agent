//! DPAPI-encrypted disk work cache for email and messaging connectors (`04 §6.8.2`, `WC-01..10`, `HOOK-GEN-17..18`).
//!
//! Layout under `<shHome>\cache\work\<typeId>\`:
//! - `<h>.json.enc` where `h` is the first 32 hex chars of SHA-256 of `<typeId>/<itemId>` (or `<typeId>/conv/<convId>`).
//! - `list.json.enc` for the last successful list / conversations snapshot.
//! - `<h>-<att16>.bin.enc` for cached attachment bytes.
//! - `index.json` storing ONLY hashed filenames, byte sizes, `fetchedAt`, and `openedAt` (never ids, subjects, or bodies).

use crate::workspace::now_epoch_ms;
use crate::secrets::sha256_hex;
#[cfg(not(windows))]
use crate::secrets::sha256_bytes;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::ptr;

#[cfg(windows)]
const ENTROPY_BYTES: &[u8] = b"OmegaAgent work cache v1";
#[cfg(windows)]
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;
const MS_PER_DAY: u64 = 86_400_000;

#[cfg(windows)]
#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[cfg(windows)]
#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        p_data_in: *const DataBlob,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;

    fn CryptUnprotectData(
        p_data_in: *const DataBlob,
        ppsz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(hmem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
}

/// Encrypt raw bytes using Windows DPAPI CurrentUser scope with `OmegaAgent work cache v1` entropy (`WC-02`).
pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    unsafe {
        let mut in_buf = plain.to_vec();
        let in_blob = DataBlob {
            cb_data: in_buf.len() as u32,
            pb_data: if in_buf.is_empty() {
                ptr::null_mut()
            } else {
                in_buf.as_mut_ptr()
            },
        };
        let mut ent_buf = ENTROPY_BYTES.to_vec();
        let ent_blob = DataBlob {
            cb_data: ent_buf.len() as u32,
            pb_data: ent_buf.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = CryptProtectData(
            &in_blob,
            ptr::null(),
            &ent_blob,
            ptr::null_mut(),
            ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        );
        if ok == 0 {
            return Err("CryptProtectData failed".into());
        }
        let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
        let result = slice.to_vec();
        LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
        Ok(result)
    }
    #[cfg(not(windows))]
    {
        unix_protect(plain)
    }
}

#[cfg(not(windows))]
const UNIX_MAGIC: &[u8; 5] = b"OMWC1";

#[cfg(not(windows))]
fn unix_workcache_key() -> [u8; 32] {
    use std::sync::OnceLock;
    static KEY: OnceLock<[u8; 32]> = OnceLock::new();
    *KEY.get_or_init(|| {
        if let Some(existing) = crate::secrets::read_secret("workcache", "MASTER_KEY") {
            return sha256_bytes(existing.as_bytes());
        }
        // Fallback file in sh_home with 0600 permissions (avoids Keychain prompts in headless/CI tests)
        let key_path = crate::config::sh_home().join(".workcache.key");
        if let Ok(raw) = fs::read_to_string(&key_path) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return sha256_bytes(trimmed.as_bytes());
            }
        }
        let generated = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        if crate::secrets::write_secret("workcache", "MASTER_KEY", &generated).is_err() {
            if let Some(parent) = key_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&key_path, &generated);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600));
            }
        }
        sha256_bytes(generated.as_bytes())
    })
}

#[cfg(not(windows))]
fn unix_hmac_sha256(key: &[u8; 32], data: &[u8]) -> [u8; 32] {
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..32 {
        ipad[i] ^= key[i];
        opad[i] ^= key[i];
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let inner_hash = sha256_bytes(&inner);
    let mut outer = Vec::with_capacity(96);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha256_bytes(&outer)
}

#[cfg(not(windows))]
fn unix_ctr_xor(key: &[u8; 32], nonce: &[u8; 16], input: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; input.len()];
    let mut block_input = [0u8; 32 + 16 + 8];
    block_input[..32].copy_from_slice(key);
    block_input[32..48].copy_from_slice(nonce);
    for (idx, chunk) in input.chunks(32).enumerate() {
        block_input[48..56].copy_from_slice(&(idx as u64).to_be_bytes());
        let ks = sha256_bytes(&block_input);
        let base = idx * 32;
        for (j, &b) in chunk.iter().enumerate() {
            out[base + j] = b ^ ks[j];
        }
    }
    out
}

#[cfg(not(windows))]
fn unix_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    let master = unix_workcache_key();
    let enc_key = sha256_bytes(&[&master[..], b"enc"].concat());
    let mac_key = sha256_bytes(&[&master[..], b"mac"].concat());
    let nonce = *uuid::Uuid::new_v4().as_bytes();
    let ct = unix_ctr_xor(&enc_key, &nonce, plain);
    let mut payload = Vec::with_capacity(UNIX_MAGIC.len() + 16 + ct.len() + 32);
    payload.extend_from_slice(UNIX_MAGIC);
    payload.extend_from_slice(&nonce);
    payload.extend_from_slice(&ct);
    let tag = unix_hmac_sha256(&mac_key, &payload);
    payload.extend_from_slice(&tag);
    Ok(payload)
}

#[cfg(not(windows))]
fn unix_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    let min_len = UNIX_MAGIC.len() + 16 + 32;
    if cipher.len() < min_len || &cipher[..UNIX_MAGIC.len()] != UNIX_MAGIC {
        return Err("Corrupted or unrecognized work cache blob.".into());
    }
    let master = unix_workcache_key();
    let enc_key = sha256_bytes(&[&master[..], b"enc"].concat());
    let mac_key = sha256_bytes(&[&master[..], b"mac"].concat());
    let body_end = cipher.len() - 32;
    let expected = unix_hmac_sha256(&mac_key, &cipher[..body_end]);
    let actual = &cipher[body_end..];
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= expected[i] ^ actual[i];
    }
    if diff != 0 {
        return Err("Work cache authentication failed.".into());
    }
    let mut nonce = [0u8; 16];
    nonce.copy_from_slice(&cipher[UNIX_MAGIC.len()..UNIX_MAGIC.len() + 16]);
    let ct = &cipher[UNIX_MAGIC.len() + 16..body_end];
    Ok(unix_ctr_xor(&enc_key, &nonce, ct))
}

/// Decrypt DPAPI bytes protected by `dpapi_protect` (`WC-02`).
pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    unsafe {
        let mut in_buf = cipher.to_vec();
        let in_blob = DataBlob {
            cb_data: in_buf.len() as u32,
            pb_data: if in_buf.is_empty() {
                ptr::null_mut()
            } else {
                in_buf.as_mut_ptr()
            },
        };
        let mut ent_buf = ENTROPY_BYTES.to_vec();
        let ent_blob = DataBlob {
            cb_data: ent_buf.len() as u32,
            pb_data: ent_buf.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = CryptUnprotectData(
            &in_blob,
            ptr::null_mut(),
            &ent_blob,
            ptr::null_mut(),
            ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        );
        if ok == 0 {
            return Err("CryptUnprotectData failed".into());
        }
        let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
        let result = slice.to_vec();
        LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
        Ok(result)
    }
    #[cfg(not(windows))]
    {
        unix_unprotect(cipher)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CacheIndexEntry {
    pub size: u64,
    pub fetched_at: u64,
    pub opened_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CacheIndex {
    pub v: u32,
    pub files: HashMap<String, CacheIndexEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedEnvelope {
    pub v: u32,
    pub type_id: String,
    pub item_id: String,
    pub kind: String,
    pub fetched_at: u64,
    pub payload: Value,
}

pub fn work_cache_root(sh_home: &Path) -> PathBuf {
    sh_home.join("cache").join("work")
}

pub fn type_cache_dir(sh_home: &Path, type_id: &str) -> PathBuf {
    work_cache_root(sh_home).join(type_id)
}

pub fn item_hash_32(type_id: &str, item_id: &str, is_conv: bool) -> String {
    let key = if is_conv {
        format!("{type_id}/conv/{item_id}")
    } else {
        format!("{type_id}/{item_id}")
    };
    sha256_hex(key.as_bytes())[..32].to_string()
}

pub fn att_file_name(type_id: &str, item_id: &str, att_id: &str) -> String {
    let h = item_hash_32(type_id, item_id, false);
    let ah = &sha256_hex(att_id.as_bytes())[..16];
    format!("{h}-{ah}.bin.enc")
}

fn load_index(dir: &Path) -> CacheIndex {
    let p = dir.join("index.json");
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<CacheIndex>(&s).ok())
        .unwrap_or(CacheIndex {
            v: 1,
            files: HashMap::new(),
        })
}

fn save_index(dir: &Path, idx: &CacheIndex) {
    let _ = fs::create_dir_all(dir);
    let p = dir.join("index.json");
    let tmp = dir.join(format!("index.json.tmp.{}", now_epoch_ms()));
    if let Ok(bytes) = serde_json::to_vec(idx) {
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, &p);
        }
    }
}

fn atomic_write_bytes(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir cache: {e}"))?;
    }
    let tmp = path.with_extension(format!("tmp.{}", now_epoch_ms()));
    fs::write(&tmp, data).map_err(|e| format!("write cache tmp: {e}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).map_err(|e| format!("rename cache tmp: {e}"))
}

/// Write a DPAPI-encrypted JSON entry (`WC-01`, `WC-06`).
pub fn write_entry(
    sh_home: &Path,
    type_id: &str,
    item_id: &str,
    kind: &str,
    is_conv: bool,
    payload: &Value,
    cache_days: u32,
    cache_max_mb: u32,
    now_ms: Option<u64>,
) -> Result<bool, String> {
    let dir = type_cache_dir(sh_home, type_id);
    if cache_days == 0 {
        clear_type_cache(sh_home, type_id);
        return Ok(false);
    }
    let now = now_ms.unwrap_or_else(now_epoch_ms);
    let fname = if item_id == "__list__" {
        "list.json.enc".to_string()
    } else {
        format!("{}.json.enc", item_hash_32(type_id, item_id, is_conv))
    };

    let env = CachedEnvelope {
        v: 1,
        type_id: type_id.to_string(),
        item_id: item_id.to_string(),
        kind: kind.to_string(),
        fetched_at: now,
        payload: payload.clone(),
    };
    let plain = serde_json::to_vec(&env).map_err(|e| format!("encode cache json: {e}"))?;
    let cipher = dpapi_protect(&plain)?;
    let max_bytes = (cache_max_mb.max(1) as u64) * 1024 * 1024;
    if cipher.len() as u64 > max_bytes {
        // Single entry larger than cap is not stored (04 §6.8.2)
        return Ok(false);
    }

    atomic_write_bytes(&dir.join(&fname), &cipher)?;
    let mut idx = load_index(&dir);
    let prev_opened = idx
        .files
        .get(&fname)
        .map(|e| e.opened_at)
        .unwrap_or(now);
    idx.files.insert(
        fname,
        CacheIndexEntry {
            size: cipher.len() as u64,
            fetched_at: now,
            opened_at: prev_opened,
        },
    );
    save_index(&dir, &idx);
    evict_type_cache(sh_home, type_id, cache_days, cache_max_mb, Some(now));
    Ok(true)
}

/// Read and decrypt a cached JSON entry; deletes corrupted/foreign blobs silently (`WC-02`, `WC-03`, `WC-04`).
pub fn read_entry(
    sh_home: &Path,
    type_id: &str,
    item_id: &str,
    is_conv: bool,
    touch_opened: bool,
    now_ms: Option<u64>,
) -> Option<CachedEnvelope> {
    let dir = type_cache_dir(sh_home, type_id);
    let fname = if item_id == "__list__" {
        "list.json.enc".to_string()
    } else {
        format!("{}.json.enc", item_hash_32(type_id, item_id, is_conv))
    };
    let path = dir.join(&fname);
    let cipher = fs::read(&path).ok()?;
    let Ok(plain) = dpapi_unprotect(&cipher) else {
        // Foreign user/machine or corrupted blob: delete silently and treat as miss (WC-02)
        let _ = fs::remove_file(&path);
        let mut idx = load_index(&dir);
        idx.files.remove(&fname);
        save_index(&dir, &idx);
        return None;
    };
    let Ok(env) = serde_json::from_slice::<CachedEnvelope>(&plain) else {
        let _ = fs::remove_file(&path);
        let mut idx = load_index(&dir);
        idx.files.remove(&fname);
        save_index(&dir, &idx);
        return None;
    };
    if touch_opened {
        let mut idx = load_index(&dir);
        if let Some(entry) = idx.files.get_mut(&fname) {
            entry.opened_at = now_ms.unwrap_or_else(now_epoch_ms);
            save_index(&dir, &idx);
        }
    }
    Some(env)
}

/// Delete a single cached entry (e.g. when `get` returns `not_found`, `04 §6.8.2`).
pub fn delete_entry(sh_home: &Path, type_id: &str, item_id: &str, is_conv: bool) {
    let dir = type_cache_dir(sh_home, type_id);
    let fname = if item_id == "__list__" {
        "list.json.enc".to_string()
    } else {
        format!("{}.json.enc", item_hash_32(type_id, item_id, is_conv))
    };
    let _ = fs::remove_file(dir.join(&fname));
    let mut idx = load_index(&dir);
    if idx.files.remove(&fname).is_some() {
        save_index(&dir, &idx);
    }
}

/// Write DPAPI-encrypted attachment bytes (`WC-09`).
pub fn write_attachment(
    sh_home: &Path,
    type_id: &str,
    item_id: &str,
    att_id: &str,
    raw_bytes: &[u8],
    cache_days: u32,
    cache_max_mb: u32,
    now_ms: Option<u64>,
) -> Result<bool, String> {
    if cache_days == 0 {
        return Ok(false);
    }
    let dir = type_cache_dir(sh_home, type_id);
    let fname = att_file_name(type_id, item_id, att_id);
    let cipher = dpapi_protect(raw_bytes)?;
    let max_bytes = (cache_max_mb.max(1) as u64) * 1024 * 1024;
    if cipher.len() as u64 > max_bytes {
        return Ok(false);
    }
    atomic_write_bytes(&dir.join(&fname), &cipher)?;
    let now = now_ms.unwrap_or_else(now_epoch_ms);
    let mut idx = load_index(&dir);
    idx.files.insert(
        fname,
        CacheIndexEntry {
            size: cipher.len() as u64,
            fetched_at: now,
            opened_at: now,
        },
    );
    save_index(&dir, &idx);
    evict_type_cache(sh_home, type_id, cache_days, cache_max_mb, Some(now));
    Ok(true)
}

/// Read DPAPI-encrypted attachment bytes (`WC-09`).
pub fn read_attachment(
    sh_home: &Path,
    type_id: &str,
    item_id: &str,
    att_id: &str,
) -> Option<Vec<u8>> {
    let dir = type_cache_dir(sh_home, type_id);
    let fname = att_file_name(type_id, item_id, att_id);
    let path = dir.join(&fname);
    let cipher = fs::read(&path).ok()?;
    match dpapi_unprotect(&cipher) {
        Ok(plain) => {
            let mut idx = load_index(&dir);
            if let Some(e) = idx.files.get_mut(&fname) {
                e.opened_at = now_epoch_ms();
                save_index(&dir, &idx);
            }
            Some(plain)
        }
        Err(_) => {
            let _ = fs::remove_file(&path);
            let mut idx = load_index(&dir);
            idx.files.remove(&fname);
            save_index(&dir, &idx);
            None
        }
    }
}

/// Enforce `cacheDays` expiry and `cacheMaxMB` LRU eviction down to < 90% of cap (`WC-06`).
pub fn evict_type_cache(
    sh_home: &Path,
    type_id: &str,
    cache_days: u32,
    cache_max_mb: u32,
    now_ms: Option<u64>,
) {
    let dir = type_cache_dir(sh_home, type_id);
    if !dir.is_dir() {
        return;
    }
    if cache_days == 0 {
        clear_type_cache(sh_home, type_id);
        return;
    }
    let now = now_ms.unwrap_or_else(now_epoch_ms);
    let max_age_ms = (cache_days as u64) * MS_PER_DAY;
    let mut idx = load_index(&dir);
    let mut changed = false;

    // 1. Delete entries neither fetched nor opened within cache_days
    let expired: Vec<String> = idx
        .files
        .iter()
        .filter(|(_, e)| {
            let last_touch = e.fetched_at.max(e.opened_at);
            now.saturating_sub(last_touch) > max_age_ms
        })
        .map(|(k, _)| k.clone())
        .collect();
    for fname in expired {
        let _ = fs::remove_file(dir.join(&fname));
        idx.files.remove(&fname);
        changed = true;
    }

    // 2. Enforce cacheMaxMB cap (evict least recently opened, then oldest fetched, down to < 90%)
    let cap_bytes = (cache_max_mb.max(1) as u64) * 1024 * 1024;
    let mut total: u64 = idx.files.values().map(|e| e.size).sum();
    if total > cap_bytes {
        let target = (cap_bytes * 9) / 10;
        let mut order: Vec<(String, u64, u64, u64)> = idx
            .files
            .iter()
            .map(|(k, e)| (k.clone(), e.opened_at, e.fetched_at, e.size))
            .collect();
        order.sort_by_key(|x| (x.1, x.2));
        for (fname, _, _, sz) in order {
            if total < target {
                break;
            }
            let _ = fs::remove_file(dir.join(&fname));
            idx.files.remove(&fname);
            total = total.saturating_sub(sz);
            changed = true;
        }
    }

    if changed {
        save_index(&dir, &idx);
    }
}

/// Clear disk work cache for a single type (`WC-07`).
pub fn clear_type_cache(sh_home: &Path, type_id: &str) {
    let dir = type_cache_dir(sh_home, type_id);
    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Clear all disk work caches across every type (`WC-07`).
pub fn clear_all_caches(sh_home: &Path) {
    let root = work_cache_root(sh_home);
    if root.exists() {
        let _ = fs::remove_dir_all(&root);
    }
}

/// Return total bytes used by work caches and per-type breakdown (`WC-07`).
pub fn cache_stats(sh_home: &Path) -> Value {
    let root = work_cache_root(sh_home);
    let mut total = 0u64;
    let mut per_type = serde_json::Map::new();
    if let Ok(rd) = fs::read_dir(&root) {
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_dir() {
                continue;
            }
            let tid = ent.file_name().to_string_lossy().to_string();
            let mut sz = 0u64;
            if let Ok(files) = fs::read_dir(&p) {
                for f in files.flatten() {
                    if let Ok(m) = f.metadata() {
                        sz += m.len();
                    }
                }
            }
            total += sz;
            per_type.insert(tid, json!(sz));
        }
    }
    json!({
        "totalBytes": total,
        "byType": per_type
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("sh-wc-{tag}-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn wc_01_02_06_07_09_dpapi_encryption_corruption_expiry_eviction_and_attachments() {
        let home = temp_home("suite");
        let t0 = 1_700_000_000_000u64;

        // WC-01: write encrypted entry; verify no plaintext id/subject/body on disk
        let payload = json!({
            "id": "msg-secret-42",
            "subject": "Quarterly Merger Plan",
            "text": "Confidential acquisition numbers 987654"
        });
        assert!(write_entry(&home, "team-mail", "msg-secret-42", "email", false, &payload, 30, 200, Some(t0)).unwrap());

        let dir = type_cache_dir(&home, "team-mail");
        let h = item_hash_32("team-mail", "msg-secret-42", false);
        assert_eq!(h.len(), 32);
        assert!(dir.join(format!("{h}.json.enc")).is_file());

        for ent in fs::read_dir(&dir).unwrap().flatten() {
            let raw = fs::read(ent.path()).unwrap();
            let lossy = String::from_utf8_lossy(&raw);
            assert!(!lossy.contains("msg-secret-42"), "id leaked in {:?}", ent.path());
            assert!(!lossy.contains("Quarterly Merger Plan"), "subject leaked");
            assert!(!lossy.contains("987654"), "body leaked");
        }

        // WC-02: round-trip decrypt succeeds; corrupted blob deleted silently & treated as miss
        let read_back = read_entry(&home, "team-mail", "msg-secret-42", false, true, Some(t0 + 1000)).unwrap();
        assert_eq!(read_back.payload["subject"], "Quarterly Merger Plan");

        let enc_path = dir.join(format!("{h}.json.enc"));
        fs::write(&enc_path, b"corrupted-foreign-dpapi-bytes").unwrap();
        assert!(read_entry(&home, "team-mail", "msg-secret-42", false, false, None).is_none());
        assert!(!enc_path.exists(), "corrupted cache file must be deleted silently");

        // WC-06: cacheDays expiry + cacheMaxMB LRU eviction + cacheDays=0 deletes all
        write_entry(&home, "team-mail", "old-1", "email", false, &json!({"subject": "Old"}), 30, 200, Some(t0)).unwrap();
        write_entry(&home, "team-mail", "new-1", "email", false, &json!({"subject": "New"}), 30, 200, Some(t0 + 25 * MS_PER_DAY)).unwrap();
        evict_type_cache(&home, "team-mail", 30, 200, Some(t0 + 35 * MS_PER_DAY));
        assert!(read_entry(&home, "team-mail", "old-1", false, false, None).is_none(), "expired entry evicted");
        assert!(read_entry(&home, "team-mail", "new-1", false, false, None).is_some(), "recent entry kept");

        // LRU eviction under 1 MB cap
        let big_body = "X".repeat(600_000);
        write_entry(&home, "team-mail", "lru-1", "email", false, &json!({"text": big_body}), 30, 1, Some(t0)).unwrap();
        write_entry(&home, "team-mail", "lru-2", "email", false, &json!({"text": big_body}), 30, 1, Some(t0 + 10)).unwrap();
        // lru-1 is oldest opened so it must be evicted when lru-2 pushes folder > 1 MB
        assert!(read_entry(&home, "team-mail", "lru-1", false, false, None).is_none());
        assert!(read_entry(&home, "team-mail", "lru-2", false, false, None).is_some());

        // WC-09: attachment bytes encrypted & cached on open/save
        write_attachment(&home, "team-mail", "m-9", "att-1", b"PDF-BINARY-CONTENT", 30, 200, Some(t0)).unwrap();
        assert_eq!(read_attachment(&home, "team-mail", "m-9", "att-1").unwrap(), b"PDF-BINARY-CONTENT");

        // cacheDays=0 deletes existing files and writes nothing
        assert!(!write_entry(&home, "team-mail", "none", "email", false, &json!({}), 0, 200, Some(t0)).unwrap());
        assert!(!dir.exists());

        // WC-07: clear_all_caches
        write_entry(&home, "chat-1", "c-1", "messages", true, &json!({"messages": []}), 30, 200, Some(t0)).unwrap();
        assert!(cache_stats(&home)["totalBytes"].as_u64().unwrap() > 0);
        clear_all_caches(&home);
        assert_eq!(cache_stats(&home)["totalBytes"].as_u64().unwrap(), 0);

        let _ = fs::remove_dir_all(&home);
    }
}
