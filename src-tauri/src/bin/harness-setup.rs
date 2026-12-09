//! Self-extracting setup stub `harness-setup.exe` (`03 §9.4`, `PKG-03`).
//!
//! Layout: `[stub bytes][appended STORE zip payload]` with 128-byte `PAYLOAD_INFO` patched by `package/build-package.ps1`.
//! Exit codes: 0 ok, 1 failed, 2 cancelled/usage, 3 WebView2 missing, 4 payload damaged/missing.

use harness_lib::doctor::detect_webview2_version;
use harness_lib::secrets::sha256_hex;
use harness_lib::zipread::extract_zip_at;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::process::Command;
use std::thread;
use std::time::Duration;

#[repr(C)]
struct PayloadInfo {
    magic: [u8; 16],
    stub_len: u64,
    payload_len: u64,
    sha256: [u8; 32],
    version: [u8; 32],
    reserved: [u8; 32],
}

#[used]
static PAYLOAD_INFO: PayloadInfo = PayloadInfo {
    magic: *b"SH-PAYLOAD-V1\0\0\0",
    stub_len: 0,
    payload_len: 0,
    sha256: [0; 32],
    version: [0; 32],
    reserved: [0; 32],
};

fn read_payload_info() -> (u64, u64, [u8; 32], String) {
    unsafe {
        let p = &PAYLOAD_INFO as *const PayloadInfo;
        let stub_len = std::ptr::read_volatile(&(*p).stub_len);
        let payload_len = std::ptr::read_volatile(&(*p).payload_len);
        let sha = std::ptr::read_volatile(&(*p).sha256);
        let ver_raw = std::ptr::read_volatile(&(*p).version);
        let end = ver_raw.iter().position(|&b| b == 0).unwrap_or(ver_raw.len());
        let ver = String::from_utf8_lossy(&ver_raw[..end]).to_string();
        (stub_len, payload_len, sha, ver)
    }
}

fn report_error(msg: &str) {
    eprintln!("Simple Harness setup: {msg}");
}

fn main() {
    let (stub_len, payload_len, expected_sha, ver) = read_payload_info();
    if stub_len == 0 || payload_len == 0 {
        report_error("The setup file is damaged or was changed after it was built. Download it again.");
        std::process::exit(4);
    }

    if detect_webview2_version().is_none() {
        report_error("Microsoft Edge WebView2 Runtime is required before installing Simple Harness.");
        std::process::exit(3);
    }

    let Ok(self_exe) = std::env::current_exe() else {
        report_error("Could not locate running setup executable.");
        std::process::exit(1);
    };

    // Verify SHA-256 of [stub_len, stub_len + payload_len) (Authenticode signature appended later sits outside)
    let mut f = match File::open(&self_exe) {
        Ok(f) => f,
        Err(e) => {
            report_error(&format!("Could not read setup executable: {e}"));
            std::process::exit(4);
        }
    };
    if f.seek(SeekFrom::Start(stub_len)).is_err() {
        report_error("The setup file is damaged or was changed after it was built. Download it again.");
        std::process::exit(4);
    }
    let mut payload_bytes = vec![0u8; payload_len as usize];
    if f.read_exact(&mut payload_bytes).is_err() {
        report_error("The setup file is damaged or was changed after it was built. Download it again.");
        std::process::exit(4);
    }
    let actual_hex = sha256_hex(&payload_bytes);
    let expected_hex: String = expected_sha.iter().map(|b| format!("{b:02x}")).collect();
    if actual_hex != expected_hex {
        report_error("The setup file is damaged or was changed after it was built. Download it again.");
        std::process::exit(4);
    }
    drop(payload_bytes);

    let tmp_dir = std::env::temp_dir().join(format!(
        "harness-setup-{}-{}",
        if ver.is_empty() { "pkg" } else { &ver },
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(e) = extract_zip_at(&self_exe, stub_len, Some(payload_len), &tmp_dir) {
        report_error(&format!("Could not unpack setup payload: {e}"));
        std::process::exit(4);
    }

    let inner_exe = tmp_dir.join("SimpleHarness").join("harness.exe");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let is_quiet = args.iter().any(|a| a == "--quiet" || a == "--install");

    let mut cmd = Command::new(&inner_exe);
    if is_quiet {
        if !args.iter().any(|a| a == "--install") {
            cmd.arg("--install");
        }
        cmd.args(&args);
    } else {
        cmd.arg("--setup");
        cmd.args(&args);
    }

    let code = match cmd.status() {
        Ok(st) => st.code().unwrap_or(1),
        Err(e) => {
            report_error(&format!("Could not start inner setup: {e}"));
            1
        }
    };

    for _ in 0..20 {
        if fs::remove_dir_all(&tmp_dir).is_ok() || !tmp_dir.exists() {
            break;
        }
        thread::sleep(Duration::from_millis(250));
    }
    std::process::exit(code);
}
