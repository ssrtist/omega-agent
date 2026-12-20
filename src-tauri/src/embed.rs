//! Embedded child WebView2 artifact browser (`03 §10.1`, `BRW-01..03`).

use crate::preview;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize,
    Position, Rect, Size, WebviewBuilder, WebviewUrl,
};

/// Wire WebView2 `NewWindowRequested` and `ContextMenuRequested` on Windows so:
/// 1) Any new-window request (`target="_blank"`, middle-click, or native "Open link in new window")
///    opens `http`/`https` or regular files outside Omega via `ShellExecuteW` (or emits a confirm
///    request for programs/scripts) instead of silently failing.
/// 2) In the native WebView2 right-click menu (e.g. inside the embedded browser), any native
///    "Open link in new window" item is replaced with **"Open outside of Omega"**.
#[cfg(windows)]
pub fn attach_webview2_link_handlers(
    core_wv: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    app: AppHandle,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_11, ICoreWebView2_2, ICoreWebView2Environment9,
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
    };
    use webview2_com::{
        ContextMenuRequestedEventHandler, CustomItemSelectedEventHandler,
        NewWindowRequestedEventHandler,
    };
    use windows_core::{Interface, HSTRING, PWSTR};

    unsafe {
        // 1. Intercept NewWindowRequested -> open outside Omega via ShellExecuteW
        let app_nw = app.clone();
        let mut nw_token = 0i64;
        let nw_handler = NewWindowRequestedEventHandler::create(Box::new(move |_sender, args| {
            if let Some(args) = args {
                let mut uri_ptr = PWSTR::null();
                let uri_str = if args.Uri(&mut uri_ptr).is_ok() && !uri_ptr.is_null() {
                    let s = uri_ptr.to_string().unwrap_or_default();
                    windows::Win32::System::Com::CoTaskMemFree(Some(uri_ptr.0 as *const _));
                    s
                } else {
                    String::new()
                };
                let _ = args.SetHandled(true);
                if !uri_str.is_empty() {
                    handle_open_outside(&app_nw, &uri_str);
                }
            }
            Ok(())
        }));
        let _ = core_wv.add_NewWindowRequested(&nw_handler, &mut nw_token);

        // 2. Replace native "Open link in new window" with "Open outside of Omega"
        if let (Ok(wv11), Ok(wv2)) = (
            core_wv.cast::<ICoreWebView2_11>(),
            core_wv.cast::<ICoreWebView2_2>(),
        ) {
            if let Ok(env) = wv2.Environment() {
                if let Ok(env9) = env.cast::<ICoreWebView2Environment9>() {
                    let app_cm = app.clone();
                    let mut cm_token = 0i64;
                    let cm_handler = ContextMenuRequestedEventHandler::create(Box::new(
                        move |_sender, args| {
                            let Some(args) = args else {
                                return Ok(());
                            };
                            let Ok(target) = args.ContextMenuTarget() else {
                                return Ok(());
                            };
                            let mut has_link = false.into();
                            if target.HasLinkUri(&mut has_link).is_err() || !has_link.as_bool() {
                                return Ok(());
                            }
                            let mut link_ptr = PWSTR::null();
                            let link_uri = if target.LinkUri(&mut link_ptr).is_ok()
                                && !link_ptr.is_null()
                            {
                                let s = link_ptr.to_string().unwrap_or_default();
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    link_ptr.0 as *const _,
                                ));
                                s
                            } else {
                                String::new()
                            };
                            if link_uri.is_empty() {
                                return Ok(());
                            }

                            let Ok(items) = args.MenuItems() else {
                                return Ok(());
                            };
                            let mut count = 0u32;
                            if items.Count(&mut count).is_err() {
                                return Ok(());
                            }

                            let mut insert_at: Option<u32> = None;
                            let mut idx = count;
                            while idx > 0 {
                                idx -= 1;
                                if let Ok(item) = items.GetValueAtIndex(idx) {
                                    let mut name_ptr = PWSTR::null();
                                    let name = if item.Name(&mut name_ptr).is_ok()
                                        && !name_ptr.is_null()
                                    {
                                        let s = name_ptr.to_string().unwrap_or_default();
                                        windows::Win32::System::Com::CoTaskMemFree(Some(
                                            name_ptr.0 as *const _,
                                        ));
                                        s
                                    } else {
                                        String::new()
                                    };
                                    let low = name.to_ascii_lowercase();
                                    if low == "openlinkinnewwindow"
                                        || low == "openlinkinnewtab"
                                        || low.contains("newwindow")
                                    {
                                        let _ = items.RemoveValueAtIndex(idx);
                                        insert_at = Some(idx);
                                    }
                                }
                            }

                            let label = HSTRING::from("Open outside of Omega");
                            if let Ok(custom) = env9.CreateContextMenuItem(
                                &label,
                                None,
                                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                            ) {
                                let app_click = app_cm.clone();
                                let uri_click = link_uri.clone();
                                let mut sel_token = 0i64;
                                let sel_handler = CustomItemSelectedEventHandler::create(Box::new(
                                    move |_s, _a| {
                                        handle_open_outside(&app_click, &uri_click);
                                        Ok(())
                                    },
                                ));
                                let _ = custom.add_CustomItemSelected(&sel_handler, &mut sel_token);
                                let pos = insert_at.unwrap_or(0);
                                let _ = items.InsertValueAtIndex(pos, &custom);
                            }
                            Ok(())
                        },
                    ));
                    let _ = wv11.add_ContextMenuRequested(&cm_handler, &mut cm_token);
                }
            }
        }
    }
}

fn handle_open_outside(app: &AppHandle, target: &str) {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return;
    }
    if preview::is_program_or_script(trimmed) {
        let _ = app.emit(
            "sh",
            vec![json!({
                "kind": "open-outside-confirm",
                "target": preview::normalize_external_target(trimmed),
            })],
        );
        return;
    }
    let _ = preview::open_external(trimmed);
}

const CHILD_LABEL: &str = "artifact";
const MAX_HIDE_CSS_BYTES: usize = 8 * 1024;

#[derive(Default)]
struct EmbedState {
    last_seq: u64,
    last_epoch: u64,
    gen: u64,
    current_url: String,
    visible: bool,
    lock_pattern: Option<String>,
    lock_allow: Vec<String>,
    hide_css: Option<String>,
}

static EMBED_STATE: Mutex<EmbedState> = Mutex::new(EmbedState {
    last_seq: 0,
    last_epoch: 0,
    gen: 0,
    current_url: String::new(),
    visible: false,
    lock_pattern: None,
    lock_allow: Vec::new(),
    hide_css: None,
});

fn hide_css_script(css: &str) -> String {
    let lit = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        "(function(){{var id='__sh_hide_css';var el=document.getElementById(id);if(!el){{el=document.createElement('style');el.id=id;(document.head||document.documentElement).appendChild(el);}}el.textContent={lit};}})();"
    )
}

/// Validate `hideSiteChromeCss` (`03 §10.1`, `BRW-03`): <= 8 KB, no `@import`, `url(`, `expression(`, `behavior:`.
pub fn validate_hide_css(css: &str) -> Result<(), String> {
    if css.len() > MAX_HIDE_CSS_BYTES {
        return Err("hideSiteChromeCss exceeds 8 KB limit.".to_string());
    }
    let low = css.to_ascii_lowercase();
    for forbidden in ["@import", "url(", "expression(", "behavior:"] {
        if low.contains(forbidden) {
            return Err(format!("hideSiteChromeCss may not contain '{forbidden}'."));
        }
    }
    Ok(())
}

/// Check if a top-level URL is permitted under `lockPaneToItemUrl` (`03 §10.1`, `BRW-02`).
pub fn is_locked_url_allowed(url: &str, item_prefix: &str, allow_prefixes: &[String]) -> bool {
    if url == "about:blank" {
        return true;
    }
    if !item_prefix.is_empty() && url.starts_with(item_prefix) {
        return true;
    }
    allow_prefixes
        .iter()
        .take(10)
        .any(|p| !p.is_empty() && url.starts_with(p))
}

fn ensure_http_url(raw: &str) -> Result<tauri::Url, String> {
    let parsed = tauri::Url::parse(raw).map_err(|e| format!("Invalid URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!("Unsupported URL scheme '{}'.", parsed.scheme()));
    }
    Ok(parsed)
}

/// Resolve DOM bounding rect `(x, y, w, h)` into exact `(Position, Size)` for the embedded child webview.
/// When `(vw, vh)` (DOM `window.innerWidth`/`innerHeight`) and `client_phys` (`main_win.inner_size()`)
/// are provided, scales directly into physical pixels — automatically accounting for OS DPI scaling,
/// Windows Accessibility `TextScaleFactor`, and WebView2 native zoom.
fn resolve_child_bounds(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    vw: Option<f64>,
    vh: Option<f64>,
    dpr: Option<f64>,
    client_phys: Option<(u32, u32)>,
    min_dim: f64,
) -> (Position, Size) {
    if let (Some(vw), Some(vh), Some((cw, ch))) = (vw, vh, client_phys) {
        if vw.is_finite() && vh.is_finite() && vw > 1.0 && vh > 1.0 && cw > 0 && ch > 0 {
            let sx = (cw as f64) / vw;
            let sy = (ch as f64) / vh;
            let px = (x * sx).round() as i32;
            let py = (y * sy).round() as i32;
            let pw = (w * sx).round().max(min_dim) as u32;
            let ph = (h * sy).round().max(min_dim) as u32;
            return (
                Position::Physical(PhysicalPosition::new(px, py)),
                Size::Physical(PhysicalSize::new(pw, ph)),
            );
        }
    }
    if let Some(d) = dpr {
        if d.is_finite() && d > 0.1 {
            let px = (x * d).round() as i32;
            let py = (y * d).round() as i32;
            let pw = (w * d).round().max(min_dim) as u32;
            let ph = (h * d).round().max(min_dim) as u32;
            return (
                Position::Physical(PhysicalPosition::new(px, py)),
                Size::Physical(PhysicalSize::new(pw, ph)),
            );
        }
    }
    (
        Position::Logical(LogicalPosition::new(x, y)),
        Size::Logical(LogicalSize::new(w.max(min_dim), h.max(min_dim))),
    )
}

fn bounds_from_args(app: &AppHandle, args: &Value, min_dim: f64) -> (Position, Size) {
    let x = args.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let y = args.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let w = args.get("w").and_then(|v| v.as_f64()).unwrap_or(400.0);
    let h = args.get("h").and_then(|v| v.as_f64()).unwrap_or(400.0);
    let vw = args.get("vw").and_then(|v| v.as_f64());
    let vh = args.get("vh").and_then(|v| v.as_f64());
    let dpr = args.get("dpr").and_then(|v| v.as_f64());
    let client_phys = app
        .get_window("main")
        .and_then(|win| win.inner_size().ok())
        .map(|s| (s.width, s.height));
    resolve_child_bounds(x, y, w, h, vw, vh, dpr, client_phys, min_dim)
}

pub fn handle_embed(app: &AppHandle, action: &str, args: &Value) -> Result<Value, String> {
    match action {
        "show" => {
            let url_str = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or("missing url")?;
            let parsed = ensure_http_url(url_str)?;
            let (position, size) = bounds_from_args(app, args, 40.0);
            let seq = args.get("seq").and_then(|v| v.as_u64()).unwrap_or(0);
            let epoch = args.get("epoch").and_then(|v| v.as_u64()).unwrap_or(0);

            let hide_css_opt = args
                .get("hideCss")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(ref css) = hide_css_opt {
                validate_hide_css(css)?;
            }

            let (reused, gen) = {
                let mut st = EMBED_STATE.lock().map_err(|_| "lock poisoned")?;
                if epoch > st.last_epoch {
                    st.last_epoch = epoch;
                    st.last_seq = 0;
                } else if seq > 0 && seq < st.last_seq {
                    return Ok(json!({ "stale": true }));
                }
                st.last_seq = seq;
                let same = st.current_url == url_str;
                if !same {
                    st.gen += 1;
                    st.current_url = url_str.to_string();
                }
                st.visible = true;
                st.hide_css = hide_css_opt.clone();
                st.lock_pattern = args
                    .pointer("/lock/pattern")
                    .and_then(|v| v.as_str())
                    .map(String::from);
                st.lock_allow = args
                    .pointer("/lock/allow")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                (same, st.gen)
            };

            let app_clone = app.clone();
            let _ = app.emit("sh", json!({ "kind": "embed-loading", "url": url_str, "gen": gen }));

            if let Some(child) = app.get_webview(CHILD_LABEL) {
                let _ = child.set_bounds(Rect { position, size });
                if !reused {
                    let _ = child.navigate(parsed);
                }
                if let Some(ref css) = hide_css_opt {
                    let _ = child.eval(&hide_css_script(css));
                }
                let _ = child.show();
            } else if let Some(main_win) = app.get_window("main") {
                let app_for_nav = app_clone.clone();
                let mut builder = WebviewBuilder::new(CHILD_LABEL, WebviewUrl::External(parsed))
                    .on_navigation(move |target_url| {
                        let u = target_url.as_str().to_string();
                        let allowed = EMBED_STATE
                            .lock()
                            .ok()
                            .map(|st| {
                                if let Some(ref pat) = st.lock_pattern {
                                    is_locked_url_allowed(&u, pat, &st.lock_allow)
                                } else {
                                    true
                                }
                            })
                            .unwrap_or(true);
                        if !allowed {
                            let _ = app_for_nav.emit(
                                "sh",
                                json!({ "kind": "embed-blocked", "url": u }),
                            );
                            return false;
                        }
                        let _ = app_for_nav.emit("sh", json!({ "kind": "embed-nav", "url": u }));
                        true
                    });
                if let Some(ref css) = hide_css_opt {
                    builder = builder.initialization_script(&hide_css_script(css));
                }
                #[cfg(not(windows))]
                {
                    let app_nw = app.clone();
                    builder = builder.on_new_window(move |url, _features| {
                        handle_open_outside(&app_nw, url.as_str());
                        tauri::webview::NewWindowResponse::Deny
                    });
                }
                let child_res = main_win.add_child(builder, position, size);
                #[cfg(windows)]
                if let Ok(child_wv) = child_res {
                    let app_wv = app.clone();
                    let _ = child_wv.with_webview(move |wv| {
                        if let Ok(core_wv) = unsafe { wv.controller().CoreWebView2() } {
                            attach_webview2_link_handlers(&core_wv, app_wv);
                        }
                    });
                }
                #[cfg(not(windows))]
                let _ = child_res;
            }

            let _ = app.emit(
                "sh",
                json!({ "kind": "embed-shown", "url": url_str, "gen": gen, "reason": "started" }),
            );
            Ok(json!({ "reused": reused, "pending": !reused, "gen": gen }))
        }
        "bounds" => {
            let (position, size) = bounds_from_args(app, args, 1.0);
            if let Some(child) = app.get_webview(CHILD_LABEL) {
                let _ = child.set_bounds(Rect { position, size });
            }
            Ok(json!({ "ok": true }))
        }
        "hide" => {
            if let Ok(mut st) = EMBED_STATE.lock() {
                st.visible = false;
            }
            if let Some(child) = app.get_webview(CHILD_LABEL) {
                let _ = child.hide();
            }
            Ok(json!({ "ok": true }))
        }
        "nav" => {
            let dir = args.get("dir").and_then(|v| v.as_str()).unwrap_or("reload");
            if let Some(child) = app.get_webview(CHILD_LABEL) {
                match dir {
                    "back" => {
                        let _ = child.eval("window.history.back()");
                    }
                    "forward" => {
                        let _ = child.eval("window.history.forward()");
                    }
                    "reload" => {
                        let _ = child.eval("window.location.reload()");
                    }
                    _ => {}
                }
            }
            Ok(json!({ "ok": true }))
        }
        "url" => {
            let cur = EMBED_STATE
                .lock()
                .map(|st| st.current_url.clone())
                .unwrap_or_default();
            Ok(json!({ "url": cur }))
        }
        "download" => {
            let kind = args
                .pointer("/source/kind")
                .and_then(|v| v.as_str())
                .unwrap_or("text");
            let val = args
                .pointer("/source/value")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("artifact");
            preview::download_artifact(kind, val, name, None)
        }
        "showfile" => {
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            preview::reveal_in_explorer(path)?;
            Ok(json!({ "ok": true }))
        }
        "downloads" => Ok(json!({
            "dir": preview::downloads_dir().to_string_lossy().to_string()
        })),
        _ => Ok(json!({ "ok": true, "action": action })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brw_02_03_lock_url_and_hide_css_validation() {
        assert!(is_locked_url_allowed(
            "https://example.com/item/123?tab=1",
            "https://example.com/item/123",
            &["https://login.example.com/".into()]
        ));
        assert!(is_locked_url_allowed(
            "https://login.example.com/oauth",
            "https://example.com/item/123",
            &["https://login.example.com/".into()]
        ));
        assert!(!is_locked_url_allowed(
            "https://evil.example.org/phish",
            "https://example.com/item/123",
            &["https://login.example.com/".into()]
        ));

        assert!(validate_hide_css("header, nav { display: none !important; }").is_ok());
        assert!(validate_hide_css("@import 'evil.css';").is_err());
        assert!(validate_hide_css("body { background: url(https://x); }").is_err());
    }

    #[test]
    fn resolve_child_bounds_handles_text_scale_and_zoom_via_viewport_ratio() {
        // Real BLACKAMD case: 2560x1392 client @ 1.00x DPI, 125% TextScaleFactor, 0.90x zoom -> dpr=1.125
        let vw = 2560.0 / 1.125;
        let vh = 1392.0 / 1.125;
        let (pos, sz) = resolve_child_bounds(
            vw - 888.8889,
            606.6667,
            888.8889,
            605.5556,
            Some(vw),
            Some(vh),
            Some(1.125),
            Some((2560, 1392)),
            40.0,
        );
        assert_eq!(pos, Position::Physical(PhysicalPosition::new(1560, 683)));
        assert_eq!(sz, Size::Physical(PhysicalSize::new(1000, 681)));

        // DPR fallback when client_phys unavailable
        let (pos2, sz2) = resolve_child_bounds(
            800.0,
            100.0,
            400.0,
            500.0,
            None,
            None,
            Some(1.5),
            None,
            1.0,
        );
        assert_eq!(pos2, Position::Physical(PhysicalPosition::new(1200, 150)));
        assert_eq!(sz2, Size::Physical(PhysicalSize::new(600, 750)));
    }
}
