//! Windows WinRT Toast Notifications & HKCU AUMID registration (`03 §10.3`, `NTF-01`).

use serde_json::{json, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Once;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const AUMID: &str = "OmegaAgent.App";
static AUMID_INIT: Once = Once::new();
static EMBEDDED_ICON: &[u8] = include_bytes!("../icons/128x128.png");

fn clip_ellipsis(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        trimmed.to_string()
    } else {
        let mut s: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('\u{2026}');
        s
    }
}

pub fn xml_escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Build the exact WinRT Toast XML (`03 §10.3`).
pub fn build_toast_xml(key: &str, title: &str, body: &str) -> String {
    let t = xml_escape(&clip_ellipsis(title, 120));
    let b = xml_escape(&clip_ellipsis(body, 200));
    let k = xml_escape(&format!("open:{key}"));
    format!(
        r#"<toast launch="{k}" activationType="foreground"><visual><binding template="ToastGeneric"><text>{t}</text><text>{b}</text></binding></visual><actions><action content="Open" arguments="{k}" activationType="foreground"/></actions></toast>"#
    )
}

/// Register `HKCU\Software\Classes\AppUserModelId\OmegaAgent.App` once per process (`03 §10.3`).
pub fn ensure_aumid_registered(sh_home: &Path) {
    AUMID_INIT.call_once(|| {
        let _ = fs::create_dir_all(sh_home);
        let icon_path = sh_home.join("notify-icon.png");
        if !icon_path.exists() {
            let _ = fs::write(&icon_path, EMBEDDED_ICON);
        }
        #[cfg(windows)]
        {
            let key = format!(r"HKCU\Software\Classes\AppUserModelId\{AUMID}");
            let mut c1 = Command::new("reg.exe");
            c1.args(["add", &key, "/v", "DisplayName", "/t", "REG_SZ", "/d", "Omega Agent", "/f"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW);
            let _ = c1.status();

            let mut c2 = Command::new("reg.exe");
            c2.args([
                "add",
                &key,
                "/v",
                "IconUri",
                "/t",
                "REG_SZ",
                "/d",
                &icon_path.to_string_lossy(),
                "/f",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
            let _ = c2.status();
        }
    });
}

/// Show a Windows toast notification (`NTF-01`), respecting `SH_NOTIFY_LOG` test seam.
pub fn show_toast(
    sh_home: &Path,
    key: &str,
    title: &str,
    body: &str,
    tag: Option<&str>,
    group: Option<&str>,
) -> Result<Value, String> {
    let xml = build_toast_xml(key, title, body);

    // Test seam (`03 §10.3`): record toast JSON to SH_NOTIFY_LOG instead of showing desktop UI
    if let Ok(log_path) = std::env::var("SH_NOTIFY_LOG") {
        if !log_path.trim().is_empty() {
            let entry = json!({
                "key": key,
                "title": clip_ellipsis(title, 120),
                "body": clip_ellipsis(body, 200),
                "tag": tag,
                "group": group,
                "xml": xml
            });
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_path) {
                let _ = writeln!(f, "{entry}");
            }
            return Ok(json!({ "sent": true, "logged": true }));
        }
    }

    ensure_aumid_registered(sh_home);

    #[cfg(windows)]
    {
        let tag_stmt = tag
            .map(|t| format!("$toast.Tag = '{}';", t.replace('\'', "''")))
            .unwrap_or_default();
        let grp_stmt = group
            .map(|g| format!("$toast.Group = '{}';", g.replace('\'', "''")))
            .unwrap_or_default();
        let ps = format!(
            "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
             [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; \
             $doc = New-Object Windows.Data.Xml.Dom.XmlDocument; \
             $doc.LoadXml($env:SH_TOAST_XML); \
             $toast = New-Object Windows.UI.Notifications.ToastNotification $doc; \
             {tag_stmt} {grp_stmt} \
             [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{AUMID}').Show($toast)"
        );
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps])
            .env("SH_TOAST_XML", &xml)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.spawn();
    }

    #[cfg(target_os = "macos")]
    {
        let t = clip_ellipsis(title, 120);
        let b = clip_ellipsis(body, 200);
        let mut cmd = Command::new("/usr/bin/osascript");
        cmd.args([
            "-e",
            "on run argv",
            "-e",
            "display notification (item 1 of argv) with title (item 2 of argv)",
            "-e",
            "end run",
            "--",
            &b,
            &t,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        let _ = cmd.spawn();
    }

    Ok(json!({ "sent": true }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntf_01_toast_xml_escapes_clips_and_logs_via_seam() {
        let xml = build_toast_xml("sess-1", "A & <B>", &"x".repeat(250));
        assert!(xml.contains("A &amp; &lt;B&gt;"));
        assert!(xml.contains("open:sess-1"));
        assert!(xml.contains('\u{2026}'));

        let tmp = std::env::temp_dir().join("sh-notify-seam-test.jsonl");
        let _ = fs::remove_file(&tmp);
        std::env::set_var("SH_NOTIFY_LOG", &tmp);
        let res = show_toast(
            &std::env::temp_dir(),
            "work:mail:42",
            "New item",
            "From Alice",
            Some("work:mail"),
            Some("work"),
        )
        .unwrap();
        std::env::remove_var("SH_NOTIFY_LOG");
        assert_eq!(res["logged"], true);
        let logged = fs::read_to_string(&tmp).unwrap();
        assert!(logged.contains("work:mail:42"));
        let _ = fs::remove_file(&tmp);
    }
}
