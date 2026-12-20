use crate::config::{atomic_write_json, default_workspace_root, expand_tilde};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MRU_CAP: usize = 15;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceMruEntry {
    pub path: String,
    pub name: String,
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkspacesFile {
    pub last: Option<String>,
    pub recent: Vec<WorkspaceMruEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceInfo {
    pub pid: u32,
    pub hwnd: isize,
    pub at: u64,
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn workspace_name(ws: &Path) -> String {
    ws.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| ws.to_string_lossy().to_string())
}

pub fn load_mru(sh_home: &Path) -> WorkspacesFile {
    let path = sh_home.join("workspaces.json");
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<WorkspacesFile>(&s).ok())
        .unwrap_or_default()
}

pub fn mru_touch(sh_home: &Path, ws: &Path) -> Result<WorkspacesFile, String> {
    let mut mru = load_mru(sh_home);
    let ws_str = ws.to_string_lossy().to_string();
    let ws_lower = ws_str.to_lowercase();
    mru.recent.retain(|e| e.path.to_lowercase() != ws_lower);
    mru.recent.insert(
        0,
        WorkspaceMruEntry {
            path: ws_str.clone(),
            name: workspace_name(ws),
            at: now_epoch_ms(),
        },
    );
    mru.recent.truncate(MRU_CAP);
    mru.last = Some(ws_str);
    let val = serde_json::to_value(&mru).map_err(|e| e.to_string())?;
    atomic_write_json(&sh_home.join("workspaces.json"), &val)?;
    Ok(mru)
}

/// Resolve workspace folder per 03 §2.2:
/// - Explicit arg: absolute → create; relative → resolve under `cwd` & create.
/// - No arg: MRU `last` (if dir exists) → config `defaultWorkspaceRoot` → `~\OmegaAgent-home\Default`.
pub fn resolve_workspace(
    arg: Option<&str>,
    cwd: &Path,
    config: &Value,
    sh_home: &Path,
) -> Result<PathBuf, String> {
    let chosen = if let Some(raw) = arg.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let p = expand_tilde(raw);
        if p.is_absolute() {
            p
        } else {
            cwd.join(p)
        }
    } else {
        let mru = load_mru(sh_home);
        if let Some(last) = mru.last.filter(|p| Path::new(p).is_dir()) {
            PathBuf::from(last)
        } else if let Some(cfg_root) = config
            .get("defaultWorkspaceRoot")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        {
            expand_tilde(cfg_root)
        } else {
            default_workspace_root()
        }
    };

    fs::create_dir_all(&chosen)
        .map_err(|e| format!("create workspace {}: {e}", chosen.display()))?;
    Ok(fs::canonicalize(&chosen).map(strip_verbatim_prefix).unwrap_or(chosen))
}

pub fn strip_verbatim_prefix(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    p
}

pub fn instance_file(ws: &Path) -> PathBuf {
    ws.join(".omega").join("instance.json")
}

pub fn write_instance(ws: &Path, hwnd: isize) -> Result<(), String> {
    let info = InstanceInfo {
        pid: std::process::id(),
        hwnd,
        at: now_epoch_ms(),
    };
    let val = serde_json::to_value(&info).map_err(|e| e.to_string())?;
    atomic_write_json(&instance_file(ws), &val)
}

pub fn remove_instance_if_ours(ws: &Path) {
    let path = instance_file(ws);
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(info) = serde_json::from_str::<InstanceInfo>(&raw) {
            if info.pid == std::process::id() {
                let _ = fs::remove_file(&path);
            }
        }
    }
}

/// If `SH_WAIT_PID` is set (restart), wait up to 20 s for that PID to exit.
pub fn wait_for_restarting_pid() {
    let Ok(raw) = std::env::var("SH_WAIT_PID") else {
        return;
    };
    let Ok(pid) = raw.trim().parse::<u32>() else {
        return;
    };
    if pid == 0 || pid == std::process::id() {
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline && is_pid_alive(pid) {
        std::thread::sleep(Duration::from_millis(120));
    }
}

/// Check `<ws>\.omega\instance.json`; if another live `omega.exe` owns this workspace,
/// restore & foreground its window and return `true` (caller should exit).
pub fn focus_existing(ws: &Path) -> bool {
    let path = instance_file(ws);
    let Ok(raw) = fs::read_to_string(&path) else {
        return false;
    };
    let Ok(info) = serde_json::from_str::<InstanceInfo>(&raw) else {
        return false;
    };
    if info.pid == 0 || info.pid == std::process::id() {
        return false;
    }
    if !is_harness_pid(info.pid) {
        return false;
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsIconic, IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE,
        };
        let hwnd = info.hwnd as HWND;
        if !hwnd.is_null() && IsWindow(hwnd) != 0 {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
            return true;
        }
    }
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "tell application \"System Events\" to set frontmost of first process whose unix id is {} to true",
            info.pid
        );
        if let Ok(st) = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", &script])
            .status()
        {
            if st.success() {
                return true;
            }
        }
    }
    false
}

#[cfg(windows)]
fn is_pid_alive(pid: u32) -> bool {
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
        let ok = GetExitCodeProcess(h, &mut code) != 0;
        CloseHandle(h);
        ok && code == STILL_ACTIVE as u32
    }
}

#[cfg(unix)]
fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(all(not(windows), not(unix)))]
fn is_pid_alive(_pid: u32) -> bool {
    false
}

#[cfg(windows)]
fn is_harness_pid(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        if !ok || len == 0 {
            return false;
        }
        let image = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
        image.ends_with("omega.exe")
    }
}

#[cfg(unix)]
fn is_harness_pid(pid: u32) -> bool {
    if !is_pid_alive(pid) {
        return false;
    }
    let Ok(out) = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let comm = String::from_utf8_lossy(&out.stdout).trim().to_ascii_lowercase();
    let base = comm.rsplit('/').next().unwrap_or(&comm);
    base == "omega" || base == "omega agent"
}

#[cfg(all(not(windows), not(unix)))]
fn is_harness_pid(_pid: u32) -> bool {
    false
}

/// Lower-case ASCII alnum slug, runs of other chars -> `-`, capped at 40 chars (03 §8.1).
pub fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "item".to_string()
    } else {
        out
    }
}

/// Create or reuse `<ws>\<typeId>-<slug>` with hidden marker `.omega-item` (03 §8.1, 04 §2.10).
pub fn ensure_item_folder(
    ws: &Path,
    type_id: &str,
    item_id: &str,
    title: &str,
) -> Result<PathBuf, String> {
    let marker_name = ".omega-item";
    // Reuse an existing marker-matched folder first
    if let Ok(entries) = fs::read_dir(ws) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let marker = p.join(marker_name);
                if let Ok(raw) = fs::read_to_string(&marker) {
                    if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                        if v["typeId"].as_str() == Some(type_id)
                            && v["itemId"].as_str() == Some(item_id)
                        {
                            return Ok(p);
                        }
                    }
                }
            }
        }
    }

    let base_name = format!("{}-{}", slugify(type_id), slugify(title));
    let mut candidate = ws.join(&base_name);
    let mut suffix = 2u32;
    while candidate.exists() {
        candidate = ws.join(format!("{base_name}-{suffix}"));
        suffix += 1;
    }

    // Safety guard: never outside workspace
    if candidate.parent() != Some(ws) {
        return Err("item folder escaped workspace".into());
    }
    fs::create_dir_all(&candidate)
        .map_err(|e| format!("create item folder {}: {e}", candidate.display()))?;
    let marker_val = json!({
        "typeId": type_id,
        "itemId": item_id,
        "title": title,
        "createdAt": now_epoch_ms()
    });
    atomic_write_json(&candidate.join(marker_name), &marker_val)?;
    Ok(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("sh-ws-{tag}-{}", Uuid::new_v4()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn mru_dedupes_case_insensitively_and_caps_at_15() {
        let home = temp_dir("mru");
        for i in 0..20 {
            let ws = home.join(format!("proj-{i}"));
            mru_touch(&home, &ws).unwrap();
        }
        let upper = home.join("PROJ-19");
        let mru = mru_touch(&home, &upper).unwrap();
        assert_eq!(mru.recent.len(), 15);
        assert_eq!(mru.recent[0].path.to_lowercase(), upper.to_string_lossy().to_lowercase());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn item_folder_reuses_marker_and_handles_clashes() {
        let ws = temp_dir("item");
        let a = ensure_item_folder(&ws, "tickets", "T-1", "Fix Login Bug!").unwrap();
        assert_eq!(a.file_name().unwrap().to_str().unwrap(), "tickets-fix-login-bug");
        // Same item reuses folder
        let a2 = ensure_item_folder(&ws, "tickets", "T-1", "Different Title").unwrap();
        assert_eq!(a, a2);
        // Different item with same title gets -2
        let b = ensure_item_folder(&ws, "tickets", "T-2", "Fix Login Bug!").unwrap();
        assert_eq!(b.file_name().unwrap().to_str().unwrap(), "tickets-fix-login-bug-2");
        let _ = fs::remove_dir_all(&ws);
    }
}
