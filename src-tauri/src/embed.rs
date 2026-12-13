//! Embedded child WebView2 artifact browser (`03 §10.1`, `BRW-01..03`).

use crate::preview;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl};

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

pub fn handle_embed(app: &AppHandle, action: &str, args: &Value) -> Result<Value, String> {
    match action {
        "show" => {
            let url_str = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or("missing url")?;
            let parsed = ensure_http_url(url_str)?;
            let x = args.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let y = args.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let w = args.get("w").and_then(|v| v.as_f64()).unwrap_or(400.0).max(40.0);
            let h = args.get("h").and_then(|v| v.as_f64()).unwrap_or(400.0).max(40.0);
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
                let _ = child.set_position(LogicalPosition::new(x, y));
                let _ = child.set_size(LogicalSize::new(w, h));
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
                let _ = main_win.add_child(
                    builder,
                    LogicalPosition::new(x, y),
                    LogicalSize::new(w, h),
                );
            }

            let _ = app.emit(
                "sh",
                json!({ "kind": "embed-shown", "url": url_str, "gen": gen, "reason": "started" }),
            );
            Ok(json!({ "reused": reused, "pending": !reused, "gen": gen }))
        }
        "bounds" => {
            let x = args.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let y = args.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let w = args.get("w").and_then(|v| v.as_f64()).unwrap_or(400.0).max(1.0);
            let h = args.get("h").and_then(|v| v.as_f64()).unwrap_or(400.0).max(1.0);
            if let Some(child) = app.get_webview(CHILD_LABEL) {
                let _ = child.set_position(LogicalPosition::new(x, y));
                let _ = child.set_size(LogicalSize::new(w, h));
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
}
