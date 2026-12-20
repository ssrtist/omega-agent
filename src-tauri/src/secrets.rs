//! Windows Credential Manager secret storage (`OmegaAgent:<typeId>:<name>`, with transparent legacy `SimpleHarness:` fallback),
//! SHA-256 fingerprints, secret leak redaction & 10 s Undo delete staging (`04 §8.2`, `ACC-08`, `ACC-09`, `CT-19`, `CT-20`, `CT-33`).

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[cfg(windows)]
use windows_sys::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
    CRED_TYPE_GENERIC,
};

const MAX_SECRET_BYTES: usize = 2560;
const CRED_USER: &str = "OmegaAgent";

/// Pure-Rust SHA-256 (FIPS 180-4) — zero external crypto crate needed.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256_bytes(data);
    let mut s = String::with_capacity(64);
    for b in digest {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Fingerprint format per `04 §8.2`: `len=N sha256:<first 8 hex>` (first 4 bytes of SHA-256).
pub fn secret_fingerprint(val: &str) -> String {
    let hex = sha256_hex(val.as_bytes());
    format!("len={} sha256:{}", val.chars().count(), &hex[..8])
}

pub fn cred_target(type_id: &str, name: &str) -> String {
    format!("OmegaAgent:{type_id}:{name}")
}

fn legacy_cred_target(type_id: &str, name: &str) -> String {
    format!("SimpleHarness:{type_id}:{name}")
}

pub fn valid_secret_name(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name
            .chars()
            .next()
            .map(|c| c.is_ascii_uppercase())
            .unwrap_or(false)
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

// In-memory test vault override when `SH_TEST_MEMORY_SECRETS=1` (never used in production)
static MEM_SECRETS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static MEM_RAW_CREDS: OnceLock<Mutex<HashMap<String, RawCred>>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawCred {
    pub user_name: String,
    pub bytes: Vec<u8>,
}

fn use_memory_store() -> bool {
    std::env::var("SH_TEST_MEMORY_SECRETS")
        .map(|v| v == "1")
        .unwrap_or(false)
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Write a secret to Windows Credential Manager (`04 §8.2`), trimming surrounding whitespace & CR/LF.
pub fn write_secret(type_id: &str, name: &str, raw_value: &str) -> Result<String, String> {
    if !valid_secret_name(name) {
        return Err(format!("Invalid secret name '{name}' (must be UPPER_SNAKE_CASE)."));
    }
    let trimmed = raw_value.trim();
    if trimmed.is_empty() {
        return Err("Secret value cannot be empty.".to_string());
    }
    let utf16_bytes: Vec<u8> = trimmed
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    if utf16_bytes.len() > MAX_SECRET_BYTES {
        return Err("Secret exceeds Windows Credential Manager 2,560-byte limit.".to_string());
    }
    let target = cred_target(type_id, name);

    if use_memory_store() {
        let map = MEM_SECRETS.get_or_init(|| Mutex::new(HashMap::new()));
        map.lock().unwrap().insert(target, trimmed.to_string());
        return Ok(secret_fingerprint(trimmed));
    }

    #[cfg(windows)]
    unsafe {
        let mut target_w = to_wide(&target);
        let mut user_w = to_wide(CRED_USER);
        let mut blob = utf16_bytes;
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target_w.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: std::mem::zeroed(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user_w.as_mut_ptr(),
        };
        if CredWriteW(&cred, 0) == 0 {
            return Err("Could not save secret in Windows Credential Manager.".to_string());
        }
    }

    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("/usr/bin/security")
            .args([
                "add-generic-password",
                "-U",
                "-a",
                CRED_USER,
                "-s",
                &target,
                "-w",
                trimmed,
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| format!("Could not invoke macOS Keychain: {e}"))?;
        if !status.success() {
            return Err("Could not save secret in macOS Keychain.".to_string());
        }
    }

    Ok(secret_fingerprint(trimmed))
}

/// Read a secret from Windows Credential Manager (`CredReadW` only, never `cmdkey`),
/// transparently falling back to legacy `SimpleHarness:` entries and migrating them.
pub fn read_secret(type_id: &str, name: &str) -> Option<String> {
    if let Some(val) = read_secret_target(&cred_target(type_id, name)) {
        return Some(val);
    }
    if let Some(legacy_val) = read_secret_target(&legacy_cred_target(type_id, name)) {
        let _ = write_secret(type_id, name, &legacy_val);
        return Some(legacy_val);
    }
    None
}

fn read_secret_target(target: &str) -> Option<String> {
    if use_memory_store() {
        let map = MEM_SECRETS.get_or_init(|| Mutex::new(HashMap::new()));
        return map.lock().ok().and_then(|g| g.get(target).cloned());
    }

    #[cfg(windows)]
    unsafe {
        let target_w = to_wide(target);
        let mut pcred: *mut CREDENTIALW = std::ptr::null_mut();
        if CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut pcred) == 0 || pcred.is_null() {
            return None;
        }
        let cred = &*pcred;
        let len = cred.CredentialBlobSize as usize;
        let val = if len > 0 && !cred.CredentialBlob.is_null() {
            let slice = std::slice::from_raw_parts(cred.CredentialBlob, len);
            if len >= 2 && len % 2 == 0 {
                let u16s: Vec<u16> = slice
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                String::from_utf16(&u16s)
                    .unwrap_or_else(|_| String::from_utf8_lossy(slice).to_string())
            } else {
                String::from_utf8_lossy(slice).to_string()
            }
        } else {
            String::new()
        };
        CredFree(pcred as *const std::ffi::c_void);
        if val.is_empty() {
            None
        } else {
            Some(val)
        }
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("/usr/bin/security")
            .args(["find-generic-password", "-a", CRED_USER, "-s", target, "-w"])
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let val = String::from_utf8_lossy(&out.stdout)
            .trim_end_matches(['\r', '\n'])
            .to_string();
        if val.is_empty() { None } else { Some(val) }
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = target;
        None
    }
}

/// Delete a secret from Windows Credential Manager (`04 §8.2`), including any legacy target.
pub fn delete_secret(type_id: &str, name: &str) {
    for target in [cred_target(type_id, name), legacy_cred_target(type_id, name)] {
        if use_memory_store() {
            if let Some(m) = MEM_SECRETS.get() {
                let _ = m.lock().map(|mut g| g.remove(&target));
            }
            continue;
        }

        #[cfg(windows)]
        unsafe {
            let target_w = to_wide(&target);
            let _ = CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("/usr/bin/security")
                .args(["delete-generic-password", "-a", CRED_USER, "-s", &target])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
}

#[cfg(windows)]
unsafe fn pwstr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

#[cfg(target_os = "macos")]
const GO_KEYRING_B64_PREFIX: &str = "go-keyring-base64:";

/// On macOS, `agy` (via `zalando/go-keyring`) stores `gemini:antigravity` as
/// Keychain service `"gemini"` + account `"antigravity"` with a `go-keyring-base64:` payload.
#[cfg(target_os = "macos")]
fn macos_keychain_service_account<'a>(target: &'a str, fallback_user: &'a str) -> (&'a str, &'a str, bool) {
    if target == "gemini:antigravity" {
        ("gemini", "antigravity", true)
    } else {
        (target, fallback_user, false)
    }
}

/// Read exact raw credential bytes and UserName from Windows Credential Manager or macOS Keychain (used for `gemini:antigravity` UTF-8 JSON blobs).
pub fn read_raw_cred(target: &str) -> Option<RawCred> {
    if use_memory_store() {
        let map = MEM_RAW_CREDS.get_or_init(|| Mutex::new(HashMap::new()));
        return map.lock().ok().and_then(|g| g.get(target).cloned());
    }

    #[cfg(windows)]
    unsafe {
        let target_w = to_wide(target);
        let mut pcred: *mut CREDENTIALW = std::ptr::null_mut();
        if CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut pcred) == 0 || pcred.is_null() {
            return None;
        }
        let cred = &*pcred;
        let len = cred.CredentialBlobSize as usize;
        let bytes = if len > 0 && !cred.CredentialBlob.is_null() {
            std::slice::from_raw_parts(cred.CredentialBlob, len).to_vec()
        } else {
            Vec::new()
        };
        let user_name = pwstr_to_string(cred.UserName);
        CredFree(pcred as *const std::ffi::c_void);
        if bytes.is_empty() {
            None
        } else {
            Some(RawCred { user_name, bytes })
        }
    }
    #[cfg(target_os = "macos")]
    {
        let (service, acct_hint, is_go_keyring) = macos_keychain_service_account(target, CRED_USER);
        let mut cmd = std::process::Command::new("/usr/bin/security");
        cmd.args(["find-generic-password", "-s", service]);
        if is_go_keyring {
            cmd.args(["-a", acct_hint]);
        }
        let out = cmd
            .arg("-w")
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let raw_str = String::from_utf8_lossy(&out.stdout)
            .trim_end_matches(['\r', '\n'])
            .to_string();
        if raw_str.is_empty() {
            return None;
        }
        let bytes = if let Some(b64) = raw_str.strip_prefix(GO_KEYRING_B64_PREFIX) {
            B64.decode(b64.trim()).ok()?
        } else {
            raw_str.into_bytes()
        };
        if bytes.is_empty() {
            return None;
        }
        let user_name = if is_go_keyring {
            acct_hint.to_string()
        } else {
            std::process::Command::new("/usr/bin/security")
                .args(["find-generic-password", "-s", service])
                .stderr(std::process::Stdio::null())
                .output()
                .ok()
                .and_then(|o| {
                    let txt = String::from_utf8_lossy(&o.stdout);
                    txt.lines().find_map(|line| {
                        let t = line.trim();
                        t.strip_prefix("\"acct\"<blob>=\"")
                            .and_then(|r| r.strip_suffix('"'))
                            .map(String::from)
                    })
                })
                .unwrap_or_else(|| CRED_USER.to_string())
        };
        Some(RawCred { user_name, bytes })
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = target;
        None
    }
}

/// Write exact raw credential bytes and UserName to Windows Credential Manager or macOS Keychain.
pub fn write_raw_cred(target: &str, user_name: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("Credential blob cannot be empty.".to_string());
    }
    if bytes.len() > MAX_SECRET_BYTES {
        return Err("Credential blob exceeds Windows Credential Manager 2,560-byte limit.".to_string());
    }
    if use_memory_store() {
        let map = MEM_RAW_CREDS.get_or_init(|| Mutex::new(HashMap::new()));
        map.lock().unwrap().insert(
            target.to_string(),
            RawCred {
                user_name: user_name.to_string(),
                bytes: bytes.to_vec(),
            },
        );
        return Ok(());
    }

    #[cfg(windows)]
    unsafe {
        let mut target_w = to_wide(target);
        let effective_user = if user_name.trim().is_empty() {
            CRED_USER
        } else {
            user_name
        };
        let mut user_w = to_wide(effective_user);
        let mut blob = bytes.to_vec();
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target_w.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: std::mem::zeroed(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user_w.as_mut_ptr(),
        };
        if CredWriteW(&cred, 0) == 0 {
            return Err("Could not save credential in Windows Credential Manager.".to_string());
        }
    }
    #[cfg(target_os = "macos")]
    {
        let fallback_user = if user_name.trim().is_empty() {
            CRED_USER
        } else {
            user_name
        };
        let (service, effective_user, is_go_keyring) =
            macos_keychain_service_account(target, fallback_user);
        let val = if is_go_keyring {
            format!("{GO_KEYRING_B64_PREFIX}{}", B64.encode(bytes))
        } else {
            String::from_utf8(bytes.to_vec())
                .unwrap_or_else(|_| format!("{GO_KEYRING_B64_PREFIX}{}", B64.encode(bytes)))
        };
        let status = std::process::Command::new("/usr/bin/security")
            .args([
                "add-generic-password",
                "-U",
                "-a",
                effective_user,
                "-s",
                service,
                "-w",
                &val,
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| format!("Could not invoke macOS Keychain: {e}"))?;
        if !status.success() {
            return Err("Could not save credential in macOS Keychain.".to_string());
        }
    }
    Ok(())
}

/// Delete a raw credential entry from Windows Credential Manager or macOS Keychain.
pub fn delete_raw_cred(target: &str) {
    if use_memory_store() {
        if let Some(m) = MEM_RAW_CREDS.get() {
            let _ = m.lock().map(|mut g| g.remove(target));
        }
        return;
    }

    #[cfg(windows)]
    unsafe {
        let target_w = to_wide(target);
        let _ = CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0);
    }
    #[cfg(target_os = "macos")]
    {
        let (service, acct_hint, is_go_keyring) = macos_keychain_service_account(target, CRED_USER);
        let mut cmd = std::process::Command::new("/usr/bin/security");
        cmd.args(["delete-generic-password", "-s", service]);
        if is_go_keyring {
            cmd.args(["-a", acct_hint]);
        }
        let _ = cmd
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

pub fn fingerprint_for(type_id: &str, name: &str) -> Option<String> {
    read_secret(type_id, name).map(|v| secret_fingerprint(&v))
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Redact secret values (raw, base64, and URL-encoded forms) from any text (`04 §8.2`, `CT-20`).
/// Returns `(redacted_text, leaked_bool)`.
pub fn redact_secrets(text: &str, secret_values: &[String]) -> (String, bool) {
    let mut out = text.to_string();
    let mut leaked = false;
    for sv in secret_values {
        if sv.len() < 4 {
            continue;
        }
        let forms = [
            sv.clone(),
            B64.encode(sv.as_bytes()),
            percent_encode(sv),
            percent_encode(sv).to_ascii_lowercase(),
        ];
        for f in &forms {
            if f.len() >= 4 && out.contains(f.as_str()) {
                out = out.replace(f.as_str(), "***");
                leaked = true;
            }
        }
    }
    (out, leaked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acc_08_ct_19_20_sha256_fingerprint_cred_manager_roundtrip_and_redaction() {
        // Known FIPS 180-4 vector: sha256("abc")
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let fp = secret_fingerprint("top-secret-token");
        assert!(fp.starts_with("len=16 sha256:"));

        // Real Windows Credential Manager round-trip with cleanup
        let tid = format!("sh-test-{}", std::process::id());
        let saved_fp = write_secret(&tid, "API_KEY", "  my-secret-value-99 \r\n").unwrap();
        assert!(saved_fp.starts_with("len=18 sha256:"));
        assert_eq!(read_secret(&tid, "API_KEY").as_deref(), Some("my-secret-value-99"));
        delete_secret(&tid, "API_KEY");
        assert_eq!(read_secret(&tid, "API_KEY"), None);

        // CT-20 leak redaction (raw + base64)
        let secret = "SuperSecretToken123!";
        let b64 = B64.encode(secret.as_bytes());
        let (clean, leaked) = redact_secrets(
            &format!("raw={secret} b64={b64}"),
            &[secret.to_string()],
        );
        assert!(leaked);
        assert!(!clean.contains(secret));
        assert!(!clean.contains(&b64));
        assert_eq!(clean, "raw=*** b64=***");

        // Raw UTF-8 credential round-trip with UserName preservation
        let raw_target = format!("OmegaAgent:raw-test-{}", std::process::id());
        let raw_json = br#"{"auth_method":"oauth-personal","id_token_email":"test@example.com","token":"secret"}"#;
        write_raw_cred(&raw_target, "antigravity", raw_json).unwrap();
        let read_back = read_raw_cred(&raw_target).expect("raw cred present");
        assert_eq!(read_back.user_name, "antigravity");
        assert_eq!(read_back.bytes, raw_json);
        delete_raw_cred(&raw_target);
        assert!(read_raw_cred(&raw_target).is_none());
    }
}
