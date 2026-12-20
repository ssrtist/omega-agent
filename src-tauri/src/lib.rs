#![recursion_limit = "256"]

pub mod accounts;
pub mod acp;
pub mod ask;
pub mod automations;
pub mod backup;
pub mod config;
pub mod connectors;
pub mod core;
pub mod doctor;
pub mod embed;
pub mod engine;
pub mod installer;
pub mod models;
pub mod notify;
pub mod permask;
pub mod preview;
pub mod profiles;
pub mod pty;
pub mod quota;
pub mod secrets;
pub mod sessions;
pub mod shellperm;
pub mod shellrun;
pub mod skills;
pub mod titlebar;
pub mod triage;
pub mod voice;
pub mod webconn;
pub mod work;
pub mod workcache;
pub mod workspace;
pub mod zipread;

use crate::config::{load_config_at, load_global_at, sh_home};
use crate::core::{Core, EmitFn};
use crate::workspace::{
    focus_existing, mru_touch, remove_instance_if_ours, resolve_workspace,
    wait_for_restarting_pid, workspace_name, write_instance,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::plugin::{Builder as PluginBuilder, TauriPlugin};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Webview, WebviewUrl, WindowEvent};

const CLOSE_GRACE: Duration = Duration::from_secs(5);

struct AppState {
    core: Arc<Core>,
}

/// PRD-08 / 03 §12 #17: ensure every Omega Agent process appends the OS SSO flag consistently.
pub fn enable_os_sso() {
    const FLAG: &str = "--enable-features=msSingleSignOnOSForPrimaryAccountIsShared";
    let cur = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default();
    if !cur.contains(FLAG) {
        let next = if cur.trim().is_empty() {
            FLAG.to_string()
        } else {
            format!("{} {}", cur.trim(), FLAG)
        };
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", next);
    }
}

/// PRD-07: main webview may only navigate to the app's own origins.
pub fn is_allowed_main_url(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.starts_with("tauri:")
        || lower.starts_with("about:")
        || lower.starts_with("data:")
        || lower.starts_with("blob:")
    {
        return true;
    }
    let rest = if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if let Some(r) = lower.strip_prefix("https://") {
        r
    } else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    // Allow tauri.localhost, localhost (with dev port in dev), or 127.0.0.1 (no explicit port in release; allow 5173 dev port in debug)
    if authority == "tauri.localhost" || authority == "localhost" || authority == "127.0.0.1" {
        return true;
    }
    #[cfg(debug_assertions)]
    if authority == "localhost:5173" || authority == "127.0.0.1:5173" {
        return true;
    }
    false
}

fn navguard_plugin() -> TauriPlugin<tauri::Wry> {
    PluginBuilder::new("omega-navguard")
        .on_navigation(|webview, url| {
            if webview.label() != "main" {
                return true;
            }
            let s = url.as_str();
            if is_allowed_main_url(s) {
                true
            } else {
                let _ = webview.app_handle().emit(
                    "sh",
                    vec![json!({
                        "kind": "link-offer",
                        "url": s,
                        "blocked": true
                    })],
                );
                false
            }
        })
        .build()
}

fn ensure_main_webview(webview: &Webview) -> Result<(), String> {
    if webview.label() != "main" {
        return Err("command restricted to main webview".into());
    }
    Ok(())
}

#[tauri::command]
async fn call(
    webview: Webview,
    state: State<'_, AppState>,
    cmd: String,
    args: Option<Value>,
) -> Result<Value, String> {
    ensure_main_webview(&webview)?;
    let core = state.core.clone();
    let payload = args.unwrap_or_else(|| json!({}));
    tauri::async_runtime::spawn_blocking(move || core.dispatch(&cmd, payload))
        .await
        .map_err(|e| format!("call join error: {e}"))?
}

/// Async per 03 §12 #16 (webview-creating commands must be async).
#[tauri::command]
async fn embed(
    webview: Webview,
    app: AppHandle,
    action: String,
    args: Option<Value>,
) -> Result<Value, String> {
    ensure_main_webview(&webview)?;
    embed::handle_embed(&app, &action, &args.unwrap_or_else(|| json!({})))
}

#[tauri::command]
async fn webread(webview: Webview, _url: String, _timeout: Option<u64>) -> Result<Value, String> {
    ensure_main_webview(&webview)?;
    Err("webread is handled via call('work_type_call') connector runtime".into())
}

#[tauri::command]
async fn zoom(webview: Webview, factor: f64) -> Result<f64, String> {
    ensure_main_webview(&webview)?;
    let clamped = factor.clamp(0.8, 1.75);
    webview
        .set_zoom(clamped)
        .map_err(|e| format!("zoom failed: {e}"))?;
    Ok(clamped)
}

#[tauri::command]
async fn titlebar(webview: Webview, app: AppHandle, theme: String) -> Result<(), String> {
    ensure_main_webview(&webview)?;
    let win = app
        .get_webview_window("main")
        .ok_or("main window not found")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let w = win.clone();
    win.run_on_main_thread(move || {
        let res = titlebar::apply(&w, &theme);
        let _ = tx.send(res);
    })
    .map_err(|e| format!("run_on_main_thread: {e}"))?;
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| "titlebar timed out".to_string())?
}

#[tauri::command]
async fn pick(
    webview: Webview,
    mode: String,
    start: Option<String>,
    title: Option<String>,
) -> Result<Vec<String>, String> {
    ensure_main_webview(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut dlg = rfd::FileDialog::new();
        if let Some(t) = title.filter(|s| !s.is_empty()) {
            dlg = dlg.set_title(t);
        }
        let dir = start
            .filter(|s| !s.is_empty())
            .map(|s| config::expand_tilde(&s))
            .filter(|p| p.is_dir())
            .unwrap_or_else(config::user_home);
        dlg = dlg.set_directory(dir);

        let paths: Vec<PathBuf> = match mode.as_str() {
            "folder" => dlg.pick_folder().into_iter().collect(),
            "folders" => dlg.pick_folders().unwrap_or_default(),
            "file" => dlg.pick_file().into_iter().collect(),
            "files" => dlg.pick_files().unwrap_or_default(),
            "zip" => dlg
                .add_filter("Zip archives", &["zip"])
                .pick_file()
                .into_iter()
                .collect(),
            other => return Err(format!("unsupported pick mode: {other}")),
        };
        Ok(paths
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect())
    })
    .await
    .map_err(|e| format!("pick join error: {e}"))?
}

#[tauri::command]
async fn setup(
    webview: Webview,
    state: State<'_, AppState>,
    action: String,
    args: Option<Value>,
) -> Result<Value, String> {
    ensure_main_webview(&webview)?;
    if action == "quit" {
        return Err("setup quit is refused in the main window".into());
    }
    let core = state.core.clone();
    let payload = args.unwrap_or_else(|| json!({}));
    let cmd = match action.as_str() {
        "doctor" => "doctor_run",
        "install" => "install_run",
        "uninstall" => "uninstall_run",
        "info" => "install_info",
        other => return Err(format!("unsupported setup action: {other}")),
    };
    tauri::async_runtime::spawn_blocking(move || core.dispatch(cmd, payload))
        .await
        .map_err(|e| format!("setup join error: {e}"))?
}

#[tauri::command]
async fn pty_open(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    args: Value,
    on_data: Channel<InvokeResponseBody>,
) -> Result<Value, String> {
    ensure_main_webview(&webview)?;
    let ws = state.core.workspace.clone();
    let agy = state.core.engine_info.path.clone();
    tauri::async_runtime::spawn_blocking(move || pty::pty_open(Some(app), &ws, &agy, args, Some(on_data)))
        .await
        .map_err(|e| format!("pty_open join error: {e}"))?
}

#[tauri::command]
async fn pty_write(webview: Webview, id: String, data: String) -> Result<(), String> {
    ensure_main_webview(&webview)?;
    pty::pty_write(&id, &data)
}

#[tauri::command]
async fn pty_resize(
    webview: Webview,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    ensure_main_webview(&webview)?;
    pty::pty_resize(&id, cols, rows)
}

#[tauri::command]
async fn pty_close(webview: Webview, id: String) -> Result<(), String> {
    ensure_main_webview(&webview)?;
    pty::pty_close(&id)
}

#[tauri::command]
async fn pty_attach(
    webview: Webview,
    id: String,
    on_data: Channel<InvokeResponseBody>,
) -> Result<Value, String> {
    ensure_main_webview(&webview)?;
    pty::pty_attach(&id, on_data)
}

#[tauri::command]
async fn pty_list(webview: Webview) -> Result<Vec<Value>, String> {
    ensure_main_webview(&webview)?;
    Ok(pty::pty_list())
}

#[tauri::command]
async fn shell_run(app: AppHandle, webview: Webview, args: Value) -> Result<Value, String> {
    ensure_main_webview(&webview)?;
    tauri::async_runtime::spawn_blocking(move || shellrun::run_shell_command(app, args))
        .await
        .map_err(|e| format!("shell_run join error: {e}"))?
}

#[tauri::command]
async fn shell_stop(webview: Webview, run: String) -> Result<(), String> {
    ensure_main_webview(&webview)?;
    shellrun::stop_run(&run);
    Ok(())
}

#[tauri::command]
async fn notify(
    webview: Webview,
    state: State<'_, AppState>,
    args: Value,
) -> Result<Value, String> {
    ensure_main_webview(&webview)?;
    let sh_home = state.core.sh_home.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("app");
        let title = args
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Omega Agent");
        let body = args.get("body").and_then(|v| v.as_str()).unwrap_or("");
        let tag = args.get("tag").and_then(|v| v.as_str());
        let group = args.get("group").and_then(|v| v.as_str());
        crate::notify::show_toast(&sh_home, key, title, body, tag, group)
    })
    .await
    .map_err(|e| format!("notify join error: {e}"))?
}

#[cfg(windows)]
fn show_fatal_box(title: &str, body: &str) {
    eprintln!("[FATAL] {title}: {body}");
    if std::env::var("SH_SETUP_NO_UI").ok().as_deref() == Some("1") {
        return;
    }
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let t: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let b: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(std::ptr::null_mut(), b.as_ptr(), t.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

#[cfg(not(windows))]
fn show_fatal_box(title: &str, body: &str) {
    eprintln!("[FATAL] {title}: {body}");
    if std::env::var("SH_SETUP_NO_UI").ok().as_deref() == Some("1") {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "display dialog (item 1 of argv) with title (item 2 of argv) buttons {\"OK\"} default button 1 with icon stop",
                "-e",
                "end run",
                "--",
                body,
                title,
            ])
            .status();
    }
}

/// On macOS, GUI apps launched from Finder/Dock inherit a minimal PATH (`/usr/bin:/bin:/usr/sbin:/sbin`).
/// Augment PATH with `~/.local/bin`, `/opt/homebrew/bin`, and `/usr/local/bin` so `agy`, `git`, and tools resolve reliably.
#[cfg(target_os = "macos")]
fn ensure_macos_gui_path() {
    let home = config::user_home();
    let extras = [
        home.join(".local").join("bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/opt/homebrew/sbin"),
        PathBuf::from("/usr/local/bin"),
    ];
    let cur = std::env::var_os("PATH").unwrap_or_default();
    let mut parts: Vec<PathBuf> = std::env::split_paths(&cur).collect();
    let mut changed = false;
    for dir in extras {
        if dir.is_dir() && !parts.iter().any(|p| p == &dir) {
            parts.insert(0, dir);
            changed = true;
        }
    }
    if changed {
        if let Ok(joined) = std::env::join_paths(parts) {
            std::env::set_var("PATH", joined);
        }
    }
}

/// On macOS, standalone modifier keys (such as Right Option `0x3D`) arrive as AppKit `flagsChanged:`
/// events rather than `keyDown:`/`keyUp:`, which `WKWebView` can miss or swallow.
/// Install a lightweight local `NSEvent` monitor to emit `voice-hotkey` transitions cleanly to the UI
/// without altering normal Option key behavior.
#[cfg(target_os = "macos")]
fn install_macos_voice_hotkey_monitor(emit: EmitFn) {
    use block2::RcBlock;
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags};
    use std::ptr::NonNull;
    use std::sync::atomic::{AtomicBool, Ordering};

    const KVK_RIGHT_OPTION: u16 = 0x3D;
    const NX_DEVICELALTKEYMASK: usize = 0x0000_0020;
    const NX_DEVICERALTKEYMASK: usize = 0x0000_0040;

    let r_opt_down = Arc::new(AtomicBool::new(false));
    let block = RcBlock::new(move |ev: NonNull<NSEvent>| -> *mut NSEvent {
        let ev_ref = unsafe { ev.as_ref() };
        if ev_ref.keyCode() == KVK_RIGHT_OPTION {
            let flags = ev_ref.modifierFlags();
            let bits = flags.bits();
            let r_bit = (bits & NX_DEVICERALTKEYMASK) != 0;
            let l_bit = (bits & NX_DEVICELALTKEYMASK) != 0;
            let opt_on = flags.contains(NSEventModifierFlags::Option);
            let is_down = if r_bit || l_bit { r_bit } else { opt_on };
            let prev = r_opt_down.swap(is_down, Ordering::SeqCst);
            if prev != is_down {
                (emit)(json!({
                    "kind": "voice-hotkey",
                    "code": "AltRight",
                    "pressed": is_down
                }));
            }
        }
        ev.as_ptr()
    });

    if let Some(monitor) = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::FlagsChanged, &block)
    } {
        // Keep the app-lifetime monitor alive until process exit.
        std::mem::forget(monitor);
    }
}

pub fn run(workspace_arg: Option<String>) {
    #[cfg(target_os = "macos")]
    ensure_macos_gui_path();

    let dbg = std::env::var("SH_DEBUG_STARTUP").ok().as_deref() == Some("1");
    let home = sh_home();
    let cfg = load_config_at(&home);
    let cwd = std::env::current_dir().unwrap_or_else(|_| config::user_home());

    let ws = match resolve_workspace(workspace_arg.as_deref(), &cwd, &cfg, &home) {
        Ok(p) => p,
        Err(e) => {
            show_fatal_box("Omega Agent", &format!("Could not open project folder: {e}"));
            return;
        }
    };
    if dbg { eprintln!("[startup] workspace={}", ws.display()); }

    wait_for_restarting_pid();
    if focus_existing(&ws) {
        if dbg { eprintln!("[startup] focused existing instance, exiting"); }
        return;
    }

    let _ = mru_touch(&home, &ws);
    enable_os_sso();
    if dbg { eprintln!("[startup] building tauri app"); }

    let saved_theme = load_global_at(&home)
        .get("theme")
        .and_then(|v| v.as_str())
        .unwrap_or("classic")
        .to_string();

    let ws_for_setup = ws.clone();
    let home_for_setup = home.clone();
    let cfg_for_setup = cfg.clone();
    let ws_for_exit = ws.clone();

    let app_result = tauri::Builder::default()
        .plugin(navguard_plugin())
        .register_uri_scheme_protocol("omega-media", |_ctx, request| {
            let range_hdr = request
                .headers()
                .get("range")
                .and_then(|v| v.to_str().ok());
            match crate::preview::read_media_range(request.uri().path(), range_hdr) {
                Ok(slice) => {
                    let mut builder = tauri::http::Response::builder()
                        .status(slice.status)
                        .header("Content-Type", slice.mime)
                        .header("Accept-Ranges", "bytes")
                        .header("Content-Length", slice.bytes.len().to_string())
                        .header("Access-Control-Allow-Origin", "*");
                    if slice.status == 206 {
                        builder = builder.header(
                            "Content-Range",
                            format!("bytes {}-{}/{}", slice.start, slice.end, slice.total_len),
                        );
                    }
                    builder.body(slice.bytes).unwrap_or_else(|_| {
                        tauri::http::Response::builder()
                            .status(500)
                            .body(Vec::new())
                            .unwrap()
                    })
                }
                Err((status, msg)) => tauri::http::Response::builder()
                    .status(status)
                    .header("Content-Type", "text/plain")
                    .body(msg.into_bytes())
                    .unwrap(),
            }
        })
        .setup(move |app| {
            let dbg_s = std::env::var("SH_DEBUG_STARTUP").ok().as_deref() == Some("1");
            if dbg_s { eprintln!("[startup] entered setup"); }
            let handle = app.handle().clone();
            let emit: EmitFn = Arc::new(move |ev: Value| {
                let _ = handle.emit("sh", vec![ev]);
            });
            #[cfg(target_os = "macos")]
            install_macos_voice_hotkey_monitor(Arc::clone(&emit));
            let core = Arc::new(Core::new(
                home_for_setup,
                ws_for_setup.clone(),
                cfg_for_setup,
                emit,
            ));
            if dbg_s { eprintln!("[startup] Core::new done"); }
            app.manage(AppState { core: core.clone() });

            let win = if let Some(w) = app.get_webview_window("main") {
                if dbg_s { eprintln!("[startup] got main window"); }
                w
            } else {
                if dbg_s { eprintln!("[startup] creating main window"); }
                tauri::WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                    .title("Omega Agent")
                    .inner_size(1600.0, 960.0)
                    .min_inner_size(1000.0, 600.0)
                    .decorations(false)
                    .visible(false)
                    .disable_drag_drop_handler()
                    .build()?
            };

            let caption = format!("{} - Omega Agent", workspace_name(&ws_for_setup));
            let _ = win.set_title(&caption);
            #[cfg(windows)]
            {
                let app_wv = app.handle().clone();
                let _ = win.with_webview(move |wv| {
                    if let Ok(core_wv) = unsafe { wv.controller().CoreWebView2() } {
                        crate::embed::attach_webview2_link_handlers(&core_wv, app_wv);
                    }
                });
            }
            #[cfg(windows)]
            if let Ok(hwnd) = win.hwnd() {
                let _ = write_instance(&ws_for_setup, hwnd.0 as isize);
            }
            #[cfg(not(windows))]
            {
                let _ = write_instance(&ws_for_setup, 0);
            }
            #[cfg(target_os = "macos")]
            {
                use tauri::menu::{MenuBuilder, PredefinedMenuItem, SubmenuBuilder};
                if let (Ok(app_menu), Ok(edit_menu), Ok(win_menu)) = (
                    SubmenuBuilder::new(app, "Omega Agent")
                        .item(&PredefinedMenuItem::about(app, None, None).unwrap())
                        .separator()
                        .item(&PredefinedMenuItem::services(app, None).unwrap())
                        .separator()
                        .item(&PredefinedMenuItem::hide(app, None).unwrap())
                        .item(&PredefinedMenuItem::hide_others(app, None).unwrap())
                        .item(&PredefinedMenuItem::show_all(app, None).unwrap())
                        .separator()
                        .item(&PredefinedMenuItem::quit(app, None).unwrap())
                        .build(),
                    SubmenuBuilder::new(app, "Edit")
                        .item(&PredefinedMenuItem::undo(app, None).unwrap())
                        .item(&PredefinedMenuItem::redo(app, None).unwrap())
                        .separator()
                        .item(&PredefinedMenuItem::cut(app, None).unwrap())
                        .item(&PredefinedMenuItem::copy(app, None).unwrap())
                        .item(&PredefinedMenuItem::paste(app, None).unwrap())
                        .item(&PredefinedMenuItem::select_all(app, None).unwrap())
                        .build(),
                    SubmenuBuilder::new(app, "Window")
                        .item(&PredefinedMenuItem::minimize(app, None).unwrap())
                        .item(&PredefinedMenuItem::maximize(app, None).unwrap())
                        .separator()
                        .item(&PredefinedMenuItem::close_window(app, None).unwrap())
                        .build(),
                ) {
                    if let Ok(menu) = MenuBuilder::new(app)
                        .items(&[&app_menu, &edit_menu, &win_menu])
                        .build()
                    {
                        let _ = app.set_menu(menu);
                    }
                }
            }
            if dbg_s { eprintln!("[startup] wrote instance.json, applying titlebar"); }
            let _ = titlebar::apply(&win, &saved_theme);
            let _ = win.show();
            if dbg_s { eprintln!("[startup] window shown!"); }

            // PRD-11: Close watchdog (5 s grace for idle windows)
            let win_for_close = win.clone();
            let core_for_close = core.clone();
            win.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { .. } = event {
                    let w = win_for_close.clone();
                    let c = core_for_close.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(CLOSE_GRACE);
                        if !c.is_close_acked() && c.idle_for_close() {
                            let _ = w.destroy();
                        }
                    });
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            call,
            embed,
            zoom,
            pick,
            webread,
            titlebar,
            setup,
            pty_open,
            pty_write,
            pty_resize,
            pty_close,
            pty_attach,
            pty_list,
            shell_run,
            shell_stop,
            notify,
        ])
        .build(tauri::generate_context!());

    match app_result {
        Ok(app) => {
            app.run(move |handle, event| {
                if let RunEvent::Exit = event {
                    if let Some(state) = handle.try_state::<AppState>() {
                        state.core.shutdown();
                    }
                    shellrun::shutdown_all();
                    pty::shutdown_all();
                    remove_instance_if_ours(&ws_for_exit);
                }
            });
        }
        Err(e) => {
            let msg = format!("{e}");
            if msg.contains("8007139F") || msg.to_lowercase().contains("not in the correct state") {
                show_fatal_box(
                    "Omega Agent",
                    "Omega Agent could not start its browser view. Another Omega Agent window from a different version is probably still open. Close every Omega Agent window (check the taskbar), then start it again.",
                );
            } else {
                show_fatal_box("Omega Agent", &format!("Startup error: {msg}"));
            }
        }
    }
}

#[cfg(test)]
mod acl {
    use super::*;
    use std::collections::BTreeSet;

    /// 03 §1.2 required test: enforces build.rs COMMANDS, lib.rs generate_handler!, and capabilities/*.json agree.
    #[test]
    fn manifest_matches_handlers_and_capabilities() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let build_rs = std::fs::read_to_string(manifest_dir.join("build.rs")).unwrap();
        let lib_rs = std::fs::read_to_string(manifest_dir.join("src").join("lib.rs")).unwrap();
        let cap_default: Value = serde_json::from_str(
            &std::fs::read_to_string(manifest_dir.join("capabilities").join("default.json"))
                .unwrap(),
        )
        .unwrap();
        let cap_term: Value = serde_json::from_str(
            &std::fs::read_to_string(manifest_dir.join("capabilities").join("terminal.json"))
                .unwrap(),
        )
        .unwrap();

        // Parse COMMANDS from build.rs
        let cmd_block = build_rs
            .split("const COMMANDS:")
            .nth(1)
            .unwrap()
            .split("];")
            .next()
            .unwrap();
        let build_cmds: BTreeSet<String> = regex::Regex::new(r#""([a-z_]+)""#)
            .unwrap()
            .captures_iter(cmd_block)
            .map(|c| c[1].to_string())
            .collect();

        // Parse generate_handler! from lib.rs
        let handler_block = lib_rs
            .split("tauri::generate_handler![")
            .nth(1)
            .unwrap()
            .split("])")
            .next()
            .unwrap();
        let handler_cmds: BTreeSet<String> = handler_block
            .split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();

        // Parse allow-* grants from capabilities/*.json (converting kebab-case -> snake_case)
        let mut cap_cmds: BTreeSet<String> = BTreeSet::new();
        for cap in [&cap_default, &cap_term] {
            for perm in cap["permissions"].as_array().unwrap() {
                if let Some(p) = perm.as_str().and_then(|s| s.strip_prefix("allow-")) {
                    cap_cmds.insert(p.replace('-', "_"));
                }
            }
        }

        assert_eq!(build_cmds, handler_cmds, "build.rs COMMANDS != generate_handler!");
        assert_eq!(build_cmds, cap_cmds, "build.rs COMMANDS != capabilities allow-* grants");
        assert_eq!(build_cmds.len(), 16);
    }

    #[test]
    fn prd_07_navguard_allows_local_and_blocks_external_urls() {
        assert!(is_allowed_main_url("http://tauri.localhost/index.html"));
        assert!(is_allowed_main_url("https://tauri.localhost/"));
        assert!(is_allowed_main_url("http://localhost/"));
        assert!(is_allowed_main_url("http://127.0.0.1/"));
        assert!(is_allowed_main_url("tauri://localhost"));
        assert!(is_allowed_main_url("about:blank"));
        assert!(is_allowed_main_url("data:text/plain,hi"));
        assert!(is_allowed_main_url("blob:http://tauri.localhost/123"));

        assert!(!is_allowed_main_url("https://example.com/"));
        assert!(!is_allowed_main_url("http://127.0.0.1:9999/"));
        assert!(!is_allowed_main_url("file:///C:/Windows/win.ini"));
    }
}
