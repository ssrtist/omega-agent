//! Raw Windows ConPTY terminal engine with Job-object tree cleanup & PowerShell OSC 133/633/7 shell hook (`03 §10.2`, `TRM-01..08`).

use crate::shellrun::resolve_powershell;
#[cfg(windows)]
use crate::shellrun::encode_utf16le_b64;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

#[cfg(windows)]
use std::os::windows::io::FromRawHandle;
#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE,
};
#[cfg(windows)]
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
#[cfg(windows)]
use windows_sys::Win32::System::Console::{
    ClosePseudoConsole, CreatePseudoConsole, ResizePseudoConsole, COORD, HPCON,
};
#[cfg(windows)]
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
#[cfg(windows)]
use windows_sys::Win32::System::Pipes::CreatePipe;
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess,
    InitializeProcThreadAttributeList, ResumeThread, UpdateProcThreadAttribute,
    WaitForSingleObject, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, INFINITE, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, STARTF_USESTDHANDLES, STARTUPINFOEXW,
};

const RING_CAP: usize = 1024 * 1024; // 1 MiB ring buffer
const CHUNK_CAP: usize = 256 * 1024; // <= 256 KB per Channel message

/// PowerShell shell-integration hook emitting OSC 133 A/B/C/D, OSC 633;E, and OSC 7 (`03 §10.2`, `TRM-06`).
pub const SHELL_HOOK: &str = r#"
$global:__sh_orig_prompt = $function:prompt
$global:__sh_last_hist = 1
function global:prompt {
  $ok = $global:?
  $ec = $global:LASTEXITCODE
  $code = if ($ok) { 0 } elseif ($ec -is [int] -and $ec -ne 0) { $ec } else { 1 }
  $e = [char]27
  $bel = [char]7
  $h = Get-History -Count 1 -ErrorAction SilentlyContinue
  if ($h -and $h.Id -gt $global:__sh_last_hist) {
    $global:__sh_last_hist = $h.Id
    $cmdLine = ($h.CommandLine -replace "[\r\n]+", ' ')
    [Console]::Write("$e]633;E;$cmdLine$bel")
    [Console]::Write("$e]133;D;$code$bel")
  }
  $cwd = (Get-Location).ProviderPath
  [Console]::Write("$e]7;file:///$($cwd -replace '\\','/')$bel")
  [Console]::Write("$e]133;A$bel")
  $global:LASTEXITCODE = $ec
  $out = if ($global:__sh_orig_prompt) { & $global:__sh_orig_prompt } else { "PS $cwd> " }
  if ($null -eq $out) { $out = "PS $cwd> " }
  "$out$e]133;B$bel"
}
"#;

const STRIP_ENV_KEYS: &[&str] = &[
    "SH_ASK_DIR",
    "SH_ASK_MODE",
    "SH_ASK_TIMEOUT",
    "SH_SESSION_ID",
    "SH_ACP_OWNER",
    "COPILOT_AGENT_SESSION_ID",
];

/// Build sorted case-insensitive UTF-16 environment block with `SH_ASK_*` etc. stripped (`TRM-01`).
pub fn build_clean_env() -> Vec<(String, String)> {
    let mut vars: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| {
            !STRIP_ENV_KEYS
                .iter()
                .any(|s| s.eq_ignore_ascii_case(k))
        })
        .collect();
    vars.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
    vars
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn build_env_block_wide(vars: &[(String, String)]) -> Vec<u16> {
    let mut block = Vec::new();
    for (k, v) in vars {
        let entry = format!("{k}={v}");
        block.extend(entry.encode_utf16());
        block.push(0);
    }
    block.push(0);
    block
}

struct PtyShared {
    ring: VecDeque<u8>,
    dropped: usize,
    pending: Vec<u8>,
    channel: Option<Channel<InvokeResponseBody>>,
    exit_code: Option<i32>,
    closed: bool,
}

struct PtySession {
    id: String,
    kind: String,
    shell_name: String,
    folder: String,
    resume_sid: Option<String>,
    pid: u32,
    #[cfg(windows)]
    hpc: usize, // HPCON stored as usize for Send
    #[cfg(any(windows, unix))]
    in_write: Mutex<Option<File>>,
    #[cfg(windows)]
    job: usize, // HANDLE
    shared: Arc<Mutex<PtyShared>>,
}

static PTY_MAP: OnceLock<Mutex<HashMap<String, Arc<PtySession>>>> = OnceLock::new();

fn pty_map() -> &'static Mutex<HashMap<String, Arc<PtySession>>> {
    PTY_MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(windows)]
fn quote_win_arg(arg: &str) -> String {
    if arg.is_empty() || arg.contains(|c: char| c.is_whitespace() || c == '"') {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}

/// Spawn a raw ConPTY terminal (`03 §10.2`, `TRM-01..07`).
pub fn pty_open(
    app: Option<AppHandle>,
    workspace: &Path,
    agy_path: &str,
    args: Value,
    on_data: Option<Channel<InvokeResponseBody>>,
) -> Result<Value, String> {
    let kind = args
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("shell")
        .to_string();
    let cols = args.get("cols").and_then(|v| v.as_u64()).unwrap_or(100).clamp(20, 400) as i16;
    let rows = args.get("rows").and_then(|v| v.as_u64()).unwrap_or(28).clamp(5, 160) as i16;
    let resume_sid = args
        .get("sessionId")
        .and_then(|v| v.as_str())
        .map(String::from);

    // Refuse duplicate resume tab (`03 §10.2`)
    if kind == "resume" {
        if let Some(ref rsid) = resume_sid {
            let map = pty_map().lock().map_err(|_| "lock poisoned")?;
            if map.values().any(|s| s.resume_sid.as_deref() == Some(rsid.as_str())) {
                return Err("This session is already open in a terminal tab.".to_string());
            }
        }
    }

    let cwd = args
        .get("cwd")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if workspace.is_dir() {
                workspace.to_path_buf()
            } else {
                crate::config::user_home()
            }
        });

    #[cfg(windows)]
    let (cmd_line, shell_name) = match kind.as_str() {
        "shell" | "skill" => {
            let (sh_name, sh_path) = resolve_powershell();
            let enc = encode_utf16le_b64(SHELL_HOOK);
            let cmd = format!(
                "{} -NoLogo -NoExit -EncodedCommand {enc}",
                quote_win_arg(&sh_path.to_string_lossy())
            );
            (cmd, sh_name)
        }
        "agy" | "copilot" => {
            let cmd = if agy_path.to_ascii_lowercase().ends_with(".cmd")
                || agy_path.to_ascii_lowercase().ends_with(".bat")
            {
                format!("cmd.exe /d /s /c \"{}\"", agy_path)
            } else {
                quote_win_arg(agy_path)
            };
            (cmd, "agy".to_string())
        }
        "resume" => {
            let rsid = resume_sid.as_deref().ok_or("missing sessionId for resume")?;
            let cmd = format!("{} --resume {}", quote_win_arg(agy_path), quote_win_arg(rsid));
            (cmd, "agy".to_string())
        }
        other => return Err(format!("Unknown terminal kind '{other}'.")),
    };

    #[cfg(unix)]
    let (unix_prog, unix_args, shell_name): (PathBuf, Vec<String>, String) = match kind.as_str() {
        "shell" | "skill" => {
            let (sh_name, sh_path) = resolve_powershell();
            (sh_path, vec!["-i".to_string()], sh_name)
        }
        "agy" | "copilot" => (PathBuf::from(agy_path), Vec::new(), "agy".to_string()),
        "resume" => {
            let rsid = resume_sid.as_deref().ok_or("missing sessionId for resume")?;
            (
                PathBuf::from(agy_path),
                vec!["--resume".to_string(), rsid.to_string()],
                "agy".to_string(),
            )
        }
        other => return Err(format!("Unknown terminal kind '{other}'.")),
    };

    let id = format!("pty-{}", Uuid::new_v4().simple());
    let folder = cwd.to_string_lossy().to_string();

    #[cfg(windows)]
    {
        let (hpc, in_write, out_read, job, proc_handle, pid) =
            spawn_conpty_windows(&cmd_line, &cwd, cols, rows)?;

        let shared = Arc::new(Mutex::new(PtyShared {
            ring: VecDeque::with_capacity(64 * 1024),
            dropped: 0,
            pending: Vec::new(),
            channel: on_data,
            exit_code: None,
            closed: false,
        }));

        let in_file = unsafe { File::from_raw_handle(in_write as *mut std::ffi::c_void) };
        let session = Arc::new(PtySession {
            id: id.clone(),
            kind: kind.clone(),
            shell_name: shell_name.clone(),
            folder: folder.clone(),
            resume_sid: resume_sid.clone(),
            pid,
            hpc,
            in_write: Mutex::new(Some(in_file)),
            job,
            shared: Arc::clone(&shared),
        });

        {
            let mut map = pty_map().lock().map_err(|_| "lock poisoned")?;
            map.insert(id.clone(), Arc::clone(&session));
        }

        // Reader thread: reads 64 KB chunks from ConPTY stdout pipe -> ring + pending
        let shared_r = Arc::clone(&shared);
        let id_r = id.clone();
        let app_r = app.clone();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            let mut out_file = unsafe { File::from_raw_handle(out_read as *mut std::ffi::c_void) };
            loop {
                let nread = match out_file.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let slice = &buf[..nread];
                if let Ok(mut g) = shared_r.lock() {
                    g.pending.extend_from_slice(slice);
                    for &b in slice {
                        if g.ring.len() >= RING_CAP {
                            g.ring.pop_front();
                            g.dropped += 1;
                        }
                        g.ring.push_back(b);
                    }
                }
            }
            drop(out_file);
            // Wait briefly for final flush then emit pty-exit
            std::thread::sleep(Duration::from_millis(30));
            let code = shared_r.lock().ok().and_then(|g| g.exit_code).unwrap_or(0);
            if let Ok(mut g) = shared_r.lock() {
                g.closed = true;
            }
            if let Some(ref a) = app_r {
                let _ = a.emit("sh", json!({ "kind": "pty-exit", "id": id_r, "code": code }));
            }
        });

        // Flusher thread: every 12 ms pushes <= 256 KB raw bytes to xterm Channel
        let shared_f = Arc::clone(&shared);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(12));
            let (chunk, chan, done) = {
                let Ok(mut g) = shared_f.lock() else { break };
                if g.pending.is_empty() {
                    if g.closed {
                        break;
                    }
                    continue;
                }
                let take = g.pending.len().min(CHUNK_CAP);
                let data: Vec<u8> = g.pending.drain(..take).collect();
                (data, g.channel.clone(), g.closed && g.pending.is_empty())
            };
            if let Some(ch) = chan {
                let _ = ch.send(InvokeResponseBody::Raw(chunk));
            }
            if done {
                break;
            }
        });

        // Waiter thread: detects process exit and emits pty-ended
        let shared_w = Arc::clone(&shared);
        let id_w = id.clone();
        let app_w = app;
        std::thread::spawn(move || {
            let h_proc = proc_handle as HANDLE;
            unsafe {
                WaitForSingleObject(h_proc, INFINITE);
                let mut code: u32 = 0;
                GetExitCodeProcess(h_proc, &mut code);
                CloseHandle(h_proc);
                if let Ok(mut g) = shared_w.lock() {
                    g.exit_code = Some(if code == STILL_ACTIVE as u32 { 0 } else { code as i32 });
                }
                if let Some(ref a) = app_w {
                    let _ = a.emit("sh", json!({ "kind": "pty-ended", "id": id_w, "code": code }));
                }
            }
        });

        Ok(json!({
            "id": id,
            "kind": kind,
            "shell": shell_name,
            "folder": folder,
            "pid": pid
        }))
    }
    #[cfg(unix)]
    {
        let (out_file, in_file, pid) =
            spawn_pty_unix(&unix_prog, &unix_args, &cwd, cols as u16, rows as u16)?;

        let shared = Arc::new(Mutex::new(PtyShared {
            ring: VecDeque::with_capacity(64 * 1024),
            dropped: 0,
            pending: Vec::new(),
            channel: on_data,
            exit_code: None,
            closed: false,
        }));

        let session = Arc::new(PtySession {
            id: id.clone(),
            kind: kind.clone(),
            shell_name: shell_name.clone(),
            folder: folder.clone(),
            resume_sid: resume_sid.clone(),
            pid,
            in_write: Mutex::new(Some(in_file)),
            shared: Arc::clone(&shared),
        });

        {
            let mut map = pty_map().lock().map_err(|_| "lock poisoned")?;
            map.insert(id.clone(), Arc::clone(&session));
        }

        // Reader thread: reads 64 KB chunks from PTY master -> ring + pending
        let shared_r = Arc::clone(&shared);
        let id_r = id.clone();
        let app_r = app.clone();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            let mut out_file = out_file;
            loop {
                let nread = match out_file.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let slice = &buf[..nread];
                if let Ok(mut g) = shared_r.lock() {
                    g.pending.extend_from_slice(slice);
                    for &b in slice {
                        if g.ring.len() >= RING_CAP {
                            g.ring.pop_front();
                            g.dropped += 1;
                        }
                        g.ring.push_back(b);
                    }
                }
            }
            drop(out_file);
            std::thread::sleep(Duration::from_millis(30));
            let code = shared_r.lock().ok().and_then(|g| g.exit_code).unwrap_or(0);
            if let Ok(mut g) = shared_r.lock() {
                g.closed = true;
            }
            if let Some(ref a) = app_r {
                let _ = a.emit("sh", json!({ "kind": "pty-exit", "id": id_r, "code": code }));
            }
        });

        // Flusher thread: every 12 ms pushes <= 256 KB raw bytes to xterm Channel
        let shared_f = Arc::clone(&shared);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(12));
            let (chunk, chan, done) = {
                let Ok(mut g) = shared_f.lock() else { break };
                if g.pending.is_empty() {
                    if g.closed {
                        break;
                    }
                    continue;
                }
                let take = g.pending.len().min(CHUNK_CAP);
                let data: Vec<u8> = g.pending.drain(..take).collect();
                (data, g.channel.clone(), g.closed && g.pending.is_empty())
            };
            if let Some(ch) = chan {
                let _ = ch.send(InvokeResponseBody::Raw(chunk));
            }
            if done {
                break;
            }
        });

        // Waiter thread: reaps child PID and emits pty-ended
        let shared_w = Arc::clone(&shared);
        let id_w = id.clone();
        let app_w = app;
        std::thread::spawn(move || {
            let mut status: libc::c_int = 0;
            let code = unsafe {
                loop {
                    let r = libc::waitpid(pid as libc::pid_t, &mut status, 0);
                    if r < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR)
                    {
                        continue;
                    }
                    break;
                }
                if libc::WIFEXITED(status) {
                    libc::WEXITSTATUS(status)
                } else if libc::WIFSIGNALED(status) {
                    128 + libc::WTERMSIG(status)
                } else {
                    0
                }
            };
            if let Ok(mut g) = shared_w.lock() {
                g.exit_code = Some(code);
            }
            if let Some(ref a) = app_w {
                let _ = a.emit("sh", json!({ "kind": "pty-ended", "id": id_w, "code": code }));
            }
        });

        Ok(json!({
            "id": id,
            "kind": kind,
            "shell": shell_name,
            "folder": folder,
            "pid": pid
        }))
    }
    #[cfg(all(not(windows), not(unix)))]
    {
        let _ = (app, on_data, cols, rows);
        Err("PTY is not supported on this OS.".to_string())
    }
}

#[cfg(windows)]
fn spawn_conpty_windows(
    cmd_line: &str,
    cwd: &Path,
    cols: i16,
    rows: i16,
) -> Result<(usize, usize, usize, usize, usize, u32), String> {
    unsafe {
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: std::ptr::null_mut(),
            bInheritHandle: 0,
        };
        let mut pty_in_read: HANDLE = INVALID_HANDLE_VALUE;
        let mut pty_in_write: HANDLE = INVALID_HANDLE_VALUE;
        let mut pty_out_read: HANDLE = INVALID_HANDLE_VALUE;
        let mut pty_out_write: HANDLE = INVALID_HANDLE_VALUE;

        if CreatePipe(&mut pty_in_read, &mut pty_in_write, &sa, 0) == 0 {
            return Err(format!("CreatePipe(in) failed: {}", GetLastError()));
        }
        if CreatePipe(&mut pty_out_read, &mut pty_out_write, &sa, 0) == 0 {
            CloseHandle(pty_in_read);
            CloseHandle(pty_in_write);
            return Err(format!("CreatePipe(out) failed: {}", GetLastError()));
        }

        let mut hpc: HPCON = 0;
        let hr = CreatePseudoConsole(COORD { X: cols, Y: rows }, pty_in_read, pty_out_write, 0, &mut hpc);
        // ConPTY duplicates the pipe ends it needs; close our copies of the child ends
        CloseHandle(pty_in_read);
        CloseHandle(pty_out_write);
        if hr != 0 {
            CloseHandle(pty_in_write);
            CloseHandle(pty_out_read);
            return Err(format!("CreatePseudoConsole failed: HRESULT 0x{hr:08x}"));
        }

        // Prepare STARTUPINFOEXW with PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE
        let mut attr_size: usize = 0;
        InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut attr_size);
        let mut attr_buf = vec![0u8; attr_size.max(64)];
        let attr_list = attr_buf.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        if InitializeProcThreadAttributeList(attr_list, 1, 0, &mut attr_size) == 0 {
            ClosePseudoConsole(hpc);
            CloseHandle(pty_in_write);
            CloseHandle(pty_out_read);
            return Err(format!("InitializeProcThreadAttributeList failed: {}", GetLastError()));
        }
        if UpdateProcThreadAttribute(
            attr_list,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            hpc as *const std::ffi::c_void,
            std::mem::size_of::<HPCON>(),
            std::ptr::null_mut(),
            std::ptr::null(),
        ) == 0
        {
            DeleteProcThreadAttributeList(attr_list);
            ClosePseudoConsole(hpc);
            CloseHandle(pty_in_write);
            CloseHandle(pty_out_read);
            return Err(format!("UpdateProcThreadAttribute failed: {}", GetLastError()));
        }

        let mut si: STARTUPINFOEXW = std::mem::zeroed();
        si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdInput = std::ptr::null_mut();
        si.StartupInfo.hStdOutput = std::ptr::null_mut();
        si.StartupInfo.hStdError = std::ptr::null_mut();
        si.lpAttributeList = attr_list;

        let mut cmd_w = to_wide_null(cmd_line);
        let cwd_w = to_wide_null(&cwd.to_string_lossy());
        let env_vars = build_clean_env();
        let env_w = build_env_block_wide(&env_vars);
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();

        let created = CreateProcessW(
            std::ptr::null(),
            cmd_w.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED,
            env_w.as_ptr() as *const std::ffi::c_void,
            cwd_w.as_ptr(),
            &si.StartupInfo,
            &mut pi,
        );
        DeleteProcThreadAttributeList(attr_list);

        if created == 0 {
            let err = GetLastError();
            ClosePseudoConsole(hpc);
            CloseHandle(pty_in_write);
            CloseHandle(pty_out_read);
            return Err(format!("CreateProcessW failed: Win32 error {err}"));
        }

        // Attach to KILL_ON_JOB_CLOSE Job object before resuming (`03 §10.2`)
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if !job.is_null() {
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            AssignProcessToJobObject(job, pi.hProcess);
        }

        ResumeThread(pi.hThread);
        CloseHandle(pi.hThread);

        Ok((
            hpc as usize,
            pty_in_write as usize,
            pty_out_read as usize,
            job as usize,
            pi.hProcess as usize,
            pi.dwProcessId,
        ))
    }
}

#[cfg(unix)]
fn resolve_unix_program(prog: &Path) -> Result<PathBuf, String> {
    if prog.is_absolute() || prog.components().count() > 1 {
        if prog.is_file() {
            return Ok(prog.to_path_buf());
        }
        return Err(format!("Executable not found: {}", prog.display()));
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(prog);
            if cand.is_file() {
                return Ok(cand);
            }
        }
    }
    let home = crate::config::user_home();
    for dir in [
        home.join(".local").join("bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/bin"),
    ] {
        let cand = dir.join(prog);
        if cand.is_file() {
            return Ok(cand);
        }
    }
    Err(format!("Executable not found on PATH: {}", prog.display()))
}

#[cfg(unix)]
fn spawn_pty_unix(
    prog: &Path,
    args: &[String],
    cwd: &Path,
    cols: u16,
    rows: u16,
) -> Result<(File, File, u32), String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let resolved = resolve_unix_program(prog)?;
    let prog_c =
        CString::new(resolved.as_os_str().as_bytes()).map_err(|_| "invalid program path")?;
    let cwd_c = CString::new(cwd.as_os_str().as_bytes()).map_err(|_| "invalid cwd path")?;

    let mut argv_c: Vec<CString> = Vec::with_capacity(args.len() + 1);
    argv_c.push(prog_c.clone());
    for a in args {
        argv_c.push(CString::new(a.as_bytes()).map_err(|_| "invalid argument")?);
    }
    let mut argv_ptrs: Vec<*const libc::c_char> = argv_c.iter().map(|s| s.as_ptr()).collect();
    argv_ptrs.push(std::ptr::null());

    let mut env_vars = build_clean_env();
    if !env_vars.iter().any(|(k, _)| k == "TERM") {
        env_vars.push(("TERM".to_string(), "xterm-256color".to_string()));
    }
    if !env_vars.iter().any(|(k, _)| k == "COLORTERM") {
        env_vars.push(("COLORTERM".to_string(), "truecolor".to_string()));
    }
    let mut envp_c: Vec<CString> = Vec::with_capacity(env_vars.len());
    for (k, v) in env_vars {
        if let Ok(cs) = CString::new(format!("{k}={v}")) {
            envp_c.push(cs);
        }
    }
    let mut envp_ptrs: Vec<*const libc::c_char> = envp_c.iter().map(|s| s.as_ptr()).collect();
    envp_ptrs.push(std::ptr::null());

    let mut master_fd: libc::c_int = -1;
    let mut slave_fd: libc::c_int = -1;
    let mut ws = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };

    unsafe {
        if libc::openpty(
            &mut master_fd,
            &mut slave_fd,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut ws,
        ) != 0
        {
            return Err(format!("openpty failed: {}", std::io::Error::last_os_error()));
        }

        let pid = libc::fork();
        if pid < 0 {
            let err = std::io::Error::last_os_error();
            libc::close(master_fd);
            libc::close(slave_fd);
            return Err(format!("fork failed: {err}"));
        }
        if pid == 0 {
            // Child process: async-signal-safe calls only
            libc::close(master_fd);
            libc::setsid();
            let _ = libc::ioctl(slave_fd, libc::TIOCSCTTY as _, 0);
            libc::dup2(slave_fd, 0);
            libc::dup2(slave_fd, 1);
            libc::dup2(slave_fd, 2);
            if slave_fd > 2 {
                libc::close(slave_fd);
            }
            let _ = libc::chdir(cwd_c.as_ptr());
            libc::execve(prog_c.as_ptr(), argv_ptrs.as_ptr(), envp_ptrs.as_ptr());
            libc::_exit(127);
        }

        // Parent process
        libc::close(slave_fd);
        let write_fd = libc::dup(master_fd);
        if write_fd < 0 {
            let err = std::io::Error::last_os_error();
            libc::close(master_fd);
            libc::kill(-pid, libc::SIGKILL);
            return Err(format!("dup(master_fd) failed: {err}"));
        }
        let out_file = File::from_raw_fd(master_fd);
        let in_file = File::from_raw_fd(write_fd);
        Ok((out_file, in_file, pid as u32))
    }
}

pub fn pty_write(id: &str, data: &str) -> Result<(), String> {
    let sess = pty_map()
        .lock()
        .map_err(|_| "lock poisoned")?
        .get(id)
        .cloned()
        .ok_or_else(|| format!("Unknown terminal '{id}'."))?;
    #[cfg(any(windows, unix))]
    {
        let mut g = sess.in_write.lock().map_err(|_| "in_write lock poisoned")?;
        let f = g.as_mut().ok_or("terminal input closed")?;
        f.write_all(data.as_bytes())
            .map_err(|e| format!("pty_write failed: {e}"))?;
        let _ = f.flush();
    }
    Ok(())
}

pub fn pty_resize(id: &str, cols: u16, rows: u16) -> Result<(), String> {
    let sess = pty_map()
        .lock()
        .map_err(|_| "lock poisoned")?
        .get(id)
        .cloned()
        .ok_or_else(|| format!("Unknown terminal '{id}'."))?;
    #[cfg(windows)]
    unsafe {
        let hr = ResizePseudoConsole(
            sess.hpc as HPCON,
            COORD {
                X: cols.clamp(20, 400) as i16,
                Y: rows.clamp(5, 160) as i16,
            },
        );
        if hr != 0 {
            return Err(format!("ResizePseudoConsole failed: HRESULT 0x{hr:08x}"));
        }
    }
    #[cfg(unix)]
    {
        let g = sess.in_write.lock().map_err(|_| "in_write lock poisoned")?;
        if let Some(f) = g.as_ref() {
            let ws = libc::winsize {
                ws_row: rows.clamp(5, 160),
                ws_col: cols.clamp(20, 400),
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            let rc = unsafe { libc::ioctl(f.as_raw_fd(), libc::TIOCSWINSZ, &ws) };
            if rc != 0 {
                return Err(format!(
                    "ioctl(TIOCSWINSZ) failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
        }
    }
    Ok(())
}

pub fn pty_attach(id: &str, on_data: Channel<InvokeResponseBody>) -> Result<Value, String> {
    let sess = pty_map()
        .lock()
        .map_err(|_| "lock poisoned")?
        .get(id)
        .cloned()
        .ok_or_else(|| format!("Unknown terminal '{id}'."))?;
    let mut g = sess.shared.lock().map_err(|_| "lock poisoned")?;
    g.channel = Some(on_data);
    let snap: Vec<u8> = g.ring.iter().copied().collect();
    Ok(json!({
        "snapshot": B64.encode(&snap),
        "dropped": g.dropped,
        "exit": g.exit_code
    }))
}

pub fn pty_close(id: &str) -> Result<(), String> {
    let sess = pty_map()
        .lock()
        .map_err(|_| "lock poisoned")?
        .remove(id);
    if let Some(s) = sess {
        close_session_handles(&s);
    }
    Ok(())
}

pub fn pty_list() -> Vec<Value> {
    pty_map()
        .lock()
        .map(|m| {
            m.values()
                .map(|s| {
                    json!({
                        "id": s.id,
                        "kind": s.kind,
                        "shell": s.shell_name,
                        "folder": s.folder,
                        "pid": s.pid,
                        "sessionId": s.resume_sid
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn is_interactive_agy_tui(kind: &str, resume_sid: &Option<String>) -> bool {
    resume_sid.is_some() || matches!(kind, "resume" | "agy" | "copilot")
}

pub fn shutdown_all() {
    let all: Vec<Arc<PtySession>> = pty_map()
        .lock()
        .map(|mut m| m.drain().map(|(_, s)| s).collect())
        .unwrap_or_default();
    if all.len() <= 1 {
        for s in all {
            close_session_handles(&s);
        }
        return;
    }
    // Close TUI tabs concurrently so multiple 2s `/quit` grace waits run in parallel on app exit
    let handles: Vec<_> = all
        .into_iter()
        .map(|s| {
            std::thread::spawn(move || {
                close_session_handles(&s);
            })
        })
        .collect();
    for h in handles {
        let _ = h.join();
    }
}

fn close_session_handles(s: &PtySession) {
    // Send `/quit` and wait up to 2s for interactive `agy` TUI tabs to flush state & release presence locks
    #[cfg(any(windows, unix))]
    if is_interactive_agy_tui(&s.kind, &s.resume_sid) {
        let still_running = s
            .shared
            .lock()
            .ok()
            .map(|g| g.exit_code.is_none())
            .unwrap_or(false);
        if still_running {
            if let Ok(mut w) = s.in_write.lock() {
                if let Some(f) = w.as_mut() {
                    let _ = f.write_all(b"/quit\r");
                    let _ = f.flush();
                }
            }
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while std::time::Instant::now() < deadline {
                let exited = s
                    .shared
                    .lock()
                    .ok()
                    .map(|g| g.exit_code.is_some())
                    .unwrap_or(true);
                if exited {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        }
    }

    if let Ok(mut g) = s.shared.lock() {
        g.closed = true;
        g.channel = None;
    }
    #[cfg(windows)]
    {
        if let Ok(mut w) = s.in_write.lock() {
            *w = None;
        }
        unsafe {
            if s.job != 0 {
                TerminateJobObject(s.job as HANDLE, 0);
                CloseHandle(s.job as HANDLE);
            }
            if s.hpc != 0 {
                ClosePseudoConsole(s.hpc as HPCON);
            }
        }
    }
    #[cfg(unix)]
    {
        if let Ok(mut w) = s.in_write.lock() {
            *w = None;
        }
        let pgid = s.pid as libc::pid_t;
        if pgid > 0 {
            unsafe {
                libc::kill(-pgid, libc::SIGHUP);
                libc::kill(-pgid, libc::SIGTERM);
            }
            let deadline = std::time::Instant::now() + Duration::from_millis(300);
            while std::time::Instant::now() < deadline {
                if s.shared
                    .lock()
                    .ok()
                    .map(|g| g.exit_code.is_some())
                    .unwrap_or(true)
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            if s.shared
                .lock()
                .ok()
                .map(|g| g.exit_code.is_none())
                .unwrap_or(false)
            {
                unsafe {
                    libc::kill(-pgid, libc::SIGKILL);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trm_01_06_07_conpty_spawns_writes_reads_resizes_and_cleans_up() {
        let clean = build_clean_env();
        assert!(!clean.iter().any(|(k, _)| k.eq_ignore_ascii_case("SH_ASK_DIR")));

        let opened = pty_open(
            None,
            &std::env::temp_dir(),
            "agy",
            json!({ "kind": "shell", "cols": 100, "rows": 25 }),
            None,
        )
        .unwrap();
        let id = opened["id"].as_str().unwrap().to_string();

        pty_resize(&id, 120, 30).unwrap();
        pty_write(&id, "echo CONPTY_M6_VERIFIED\r\n").unwrap();

        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut saw_marker = false;
        while std::time::Instant::now() < deadline {
            if let Some(sess) = pty_map().lock().unwrap().get(&id).cloned() {
                let bytes: Vec<u8> = sess.shared.lock().unwrap().ring.iter().copied().collect();
                let txt = String::from_utf8_lossy(&bytes);
                if txt.contains("CONPTY_M6_VERIFIED") {
                    saw_marker = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(120));
        }

        pty_close(&id).unwrap();
        assert!(saw_marker, "ConPTY did not output CONPTY_M6_VERIFIED");
    }

    #[test]
    fn interactive_agy_tui_detection() {
        assert!(is_interactive_agy_tui("resume", &Some("cid-1".into())));
        assert!(is_interactive_agy_tui("agy", &None));
        assert!(is_interactive_agy_tui("shell", &Some("cid-2".into())));
        assert!(!is_interactive_agy_tui("shell", &None));
        assert!(!is_interactive_agy_tui("skill", &None));
    }
}
