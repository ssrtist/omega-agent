use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use tauri::{AppHandle, Emitter};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MAX_OUTPUT_BYTES: usize = 1024 * 1024; // 1 MiB cap per 03 §10.2
const CHUNK_BYTES: usize = 8192;

static ACTIVE_RUNS: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();

fn runs_map() -> &'static Mutex<HashMap<String, u32>> {
    ACTIVE_RUNS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn valid_run_id(id: &str) -> bool {
    (4..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub fn valid_shell_key(key: &str) -> bool {
    (6..=64).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Resolve the platform default shell:
/// - Windows: `pwsh.exe` on PATH → `%ProgramFiles%\PowerShell\7\pwsh.exe` → `powershell.exe` (03 §10.2).
/// - macOS / Unix: `$SHELL` → `/bin/zsh` → `/bin/bash` → `/bin/sh`.
pub fn resolve_powershell() -> (String, PathBuf) {
    #[cfg(windows)]
    {
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let cand = dir.join("pwsh.exe");
                if cand.is_file() {
                    return ("pwsh".to_string(), cand);
                }
            }
        }
        if let Ok(pf) = std::env::var("ProgramFiles") {
            let cand = PathBuf::from(pf).join("PowerShell").join("7").join("pwsh.exe");
            if cand.is_file() {
                return ("pwsh".to_string(), cand);
            }
        }
        (
            "powershell".to_string(),
            PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"),
        )
    }
    #[cfg(not(windows))]
    {
        if let Ok(sh) = std::env::var("SHELL") {
            let p = PathBuf::from(sh.trim());
            if p.is_file() {
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("sh")
                    .to_string();
                return (name, p);
            }
        }
        for cand in ["/bin/zsh", "/bin/bash", "/bin/sh"] {
            let p = PathBuf::from(cand);
            if p.is_file() {
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("sh")
                    .to_string();
                return (name, p);
            }
        }
        ("sh".to_string(), PathBuf::from("/bin/sh"))
    }
}

/// PowerShell wrapper script per 03 §10.2: sets UTF-8 stdout, parses with `Parser::ParseInput`,
/// runs each top-level statement, prefixes errors with `ERROR: `, and returns deterministic exit code.
#[cfg(windows)]
const PS_RUNNER_SCRIPT: &str = r#"
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$PSStyle.OutputRendering = 'PlainText' 2>$null
$bytes = [Convert]::FromBase64String($env:SH_SHELL_COMMAND)
$cmd = [System.Text.Encoding]::UTF8.GetString($bytes)
$tokens = $null
$parseErr = $null
$ast = [System.Management.Automation.Language.Parser]::ParseInput($cmd, [ref]$tokens, [ref]$parseErr)
if ($parseErr -and $parseErr.Count -gt 0) {
  foreach ($pe in $parseErr) { Write-Output ("ERROR: " + $pe.Message) }
  exit 1
}
$errBefore = $Error.Count
$global:LASTEXITCODE = 0
foreach ($st in $ast.EndBlock.Statements) {
  try {
    . ([ScriptBlock]::Create($st.Extent.Text)) *>&1 | ForEach-Object {
      if ($_ -is [System.Management.Automation.ErrorRecord]) {
        Write-Output ("ERROR: " + $_.ToString())
      } else {
        $_
      }
    } | Out-String -Stream -Width 160
  } catch {
    Write-Output ("ERROR: " + $_.Exception.Message)
    exit 1
  }
}
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if ($Error.Count -gt $errBefore) { exit 1 }
exit 0
"#;

pub fn encode_utf16le_b64(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for u in script.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    B64.encode(bytes)
}

pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut c = Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = c.status();
    }
    #[cfg(unix)]
    unsafe {
        let pgid = pid as libc::pid_t;
        if pgid > 0 {
            libc::kill(-pgid, libc::SIGTERM);
            libc::kill(-pgid, libc::SIGKILL);
        }
    }
}

pub fn stop_run(run_id: &str) {
    if let Ok(mut map) = runs_map().lock() {
        if let Some(pid) = map.remove(run_id) {
            kill_tree(pid);
        }
    }
}

pub fn shutdown_all() {
    if let Ok(mut map) = runs_map().lock() {
        for (_, pid) in map.drain() {
            kill_tree(pid);
        }
    }
}

pub fn run_shell_command(app: AppHandle, args: Value) -> Result<Value, String> {
    let run_id = args
        .get("run")
        .and_then(|v| v.as_str())
        .ok_or("missing run id")?
        .to_string();
    if !valid_run_id(&run_id) {
        return Err("invalid run id".into());
    }
    let cwd_str = args
        .get("cwd")
        .and_then(|v| v.as_str())
        .ok_or("missing cwd")?;
    let cwd = Path::new(cwd_str);
    if !cwd.is_dir() {
        return Err(format!("cwd does not exist: {cwd_str}"));
    }
    let command = args
        .get("command")
        .and_then(|v| v.as_str())
        .ok_or("missing command")?;

    let (shell_name, shell_path) = resolve_powershell();

    let mut proc = Command::new(&shell_path);
    #[cfg(windows)]
    {
        let encoded_script = encode_utf16le_b64(PS_RUNNER_SCRIPT);
        let encoded_cmd = B64.encode(command.as_bytes());
        proc.args([
            "-NoLogo",
            "-NonInteractive",
            "-OutputFormat",
            "Text",
            "-EncodedCommand",
            &encoded_script,
        ])
        .env("SH_SHELL_COMMAND", encoded_cmd)
        .creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        proc.args(["-lc", command]);
        unsafe {
            proc.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
    }
    proc.current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = proc
        .spawn()
        .map_err(|e| format!("failed to start {shell_name}: {e}"))?;
    let pid = child.id();

    if let Ok(mut map) = runs_map().lock() {
        map.insert(run_id.clone(), pid);
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let app_clone = app.clone();
    let run_clone = run_id.clone();

    std::thread::spawn(move || {
        let t0 = Instant::now();
        let total = Arc::new(Mutex::new(0usize));

        let pump = |stream: Option<Box<dyn Read + Send>>, is_err: bool| {
            let app_c = app_clone.clone();
            let run_c = run_clone.clone();
            let tot_c = total.clone();
            std::thread::spawn(move || {
                let Some(mut r) = stream else { return };
                let mut buf = [0u8; CHUNK_BYTES];
                let mut truncated_notice = false;
                loop {
                    match r.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let mut guard = tot_c.lock().unwrap();
                            if *guard >= MAX_OUTPUT_BYTES {
                                if !truncated_notice {
                                    truncated_notice = true;
                                    let _ = app_c.emit(
                                        "sh-shell",
                                        json!({
                                            "kind": "out",
                                            "run": run_c,
                                            "text": "\n… output cap (1 MiB) reached\n",
                                            "err": true
                                        }),
                                    );
                                }
                                continue;
                            }
                            let keep = (MAX_OUTPUT_BYTES - *guard).min(n);
                            *guard += keep;
                            drop(guard);
                            let text = String::from_utf8_lossy(&buf[..keep]).to_string();
                            let _ = app_c.emit(
                                "sh-shell",
                                json!({
                                    "kind": "out",
                                    "run": run_c,
                                    "text": text,
                                    "err": is_err
                                }),
                            );
                        }
                    }
                }
            })
        };

        let h1 = pump(stdout.map(|s| Box::new(s) as Box<dyn Read + Send>), false);
        let h2 = pump(stderr.map(|s| Box::new(s) as Box<dyn Read + Send>), true);
        let status = child.wait().ok();
        let _ = h1.join();
        let _ = h2.join();

        if let Ok(mut map) = runs_map().lock() {
            map.remove(&run_clone);
        }

        let code = status.and_then(|s| s.code()).unwrap_or(-1);
        let ms = t0.elapsed().as_millis() as u64;
        let _ = app_clone.emit(
            "sh-shell",
            json!({
                "kind": "end",
                "run": run_clone,
                "code": code,
                "ms": ms
            }),
        );
    });

    Ok(json!({
        "run": run_id,
        "pid": pid,
        "shell": shell_name,
        "shellPath": shell_path.to_string_lossy().to_string(),
        "cwd": cwd.to_string_lossy().to_string()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmp_09_validates_run_and_shell_keys_and_resolves_powershell() {
        assert!(valid_run_id("run-1234"));
        assert!(!valid_run_id("a"));
        assert!(!valid_run_id("bad_id!"));

        assert!(valid_shell_key("new-123456"));
        assert!(!valid_shell_key("../evil"));

        let (name, path) = resolve_powershell();
        #[cfg(windows)]
        assert!(name == "pwsh" || name == "powershell");
        #[cfg(not(windows))]
        assert!(!name.is_empty());
        assert!(path.is_file());
    }
}
