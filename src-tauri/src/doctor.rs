//! Doctor diagnostics (`DOC-01..04`, `03 §9.6`), Antigravity CLI accounts (`ACC-01..03`),
//! and manual Update check (`UPD-01..03`, `03 §9.7`).

use crate::connectors::ConnectorRuntime;
use crate::engine::EngineResolveInfo;
use crate::secrets;
use crate::workspace::now_epoch_ms;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Check WebView runtime version: WebView2 on Windows, WKWebView (macOS version) on macOS (`03 §9.6`).
pub fn detect_webview2_version() -> Option<String> {
    #[cfg(windows)]
    {
        let keys = [
            r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            r"HKCU\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            r"HKLM\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ];
        for key in keys {
            let mut cmd = Command::new("reg.exe");
            cmd.args(["query", key, "/v", "pv"]);
            cmd.creation_flags(CREATE_NO_WINDOW);
            if let Ok(out) = cmd.output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    for line in s.lines() {
                        if line.contains("pv") && line.contains("REG_SZ") {
                            if let Some(ver) = line.split_whitespace().last() {
                                if !ver.is_empty() && ver != "0.0.0.0" {
                                    return Some(ver.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .ok()?;
        if out.status.success() {
            let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !ver.is_empty() {
                return Some(format!("macOS {ver} WKWebView"));
            }
        }
        Some("WKWebView".to_string())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        Some("WebKitGTK".to_string())
    }
}

fn probe_acp_handshake(agy_path: &str) -> Result<u64, String> {
    let t0 = Instant::now();
    let mut cmd = Command::new(agy_path);
    cmd.args(["acp", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().map_err(|e| format!("spawn agy acp: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": 1, "clientCapabilities": {} }
        });
        let _ = writeln!(stdin, "{req}");
        let _ = stdin.flush();
    }
    let mut ok = false;
    if let Some(stdout) = child.stdout.take() {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        if reader.read_line(&mut line).is_ok() && line.contains("protocolVersion") {
            ok = true;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    if ok {
        Ok(t0.elapsed().as_millis() as u64)
    } else {
        Err("ACP did not answer initialize.".into())
    }
}

fn probe_cmd_version(prog: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(prog);
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if txt.is_empty() {
        Some(String::from_utf8_lossy(&out.stderr).trim().to_string())
    } else {
        Some(txt.lines().next().unwrap_or("").to_string())
    }
}

/// Run full Doctor diagnostics (`DOC-01..04`, `03 §9.6`).
pub fn run_doctor(
    engine_info: &EngineResolveInfo,
    connectors: Option<&ConnectorRuntime>,
    probe_acp: bool,
) -> Value {
    let mut checks: Vec<Value> = Vec::new();
    let mut core_ok = true;

    // 1. WebView runtime (core)
    let wv_label = if cfg!(target_os = "macos") {
        "WKWebView Runtime"
    } else {
        "WebView2 Runtime"
    };
    if let Some(wv) = detect_webview2_version() {
        checks.push(json!({
            "id": "webview2",
            "label": wv_label,
            "core": true,
            "status": "ok",
            "detail": if cfg!(windows) { format!("Version {wv}") } else { wv },
            "fix": null
        }));
    } else {
        core_ok = false;
        checks.push(json!({
            "id": "webview2",
            "label": wv_label,
            "core": true,
            "status": "fail",
            "detail": "Microsoft Edge WebView2 Evergreen Runtime not found.",
            "fix": { "kind": "link", "label": "Download WebView2", "target": "https://developer.microsoft.com/microsoft-edge/webview2/" }
        }));
    }

    // 2. Antigravity CLI >= 1.5.0 (core)
    let agy_ready = engine_info.found && engine_info.version_ok;
    if agy_ready {
        checks.push(json!({
            "id": "agy",
            "label": "Antigravity CLI (agy)",
            "core": true,
            "status": "ok",
            "detail": format!("{} ({})", engine_info.version.as_deref().unwrap_or("found"), engine_info.path),
            "fix": null
        }));
    } else {
        core_ok = false;
        checks.push(json!({
            "id": "agy",
            "label": "Antigravity CLI (agy)",
            "core": true,
            "status": "fail",
            "detail": engine_info.error.clone().unwrap_or_else(|| "Install Antigravity CLI 1.5.0 or newer and put agy on PATH.".into()),
            "fix": { "kind": "action", "id": "agy-login", "label": "Check again" }
        }));
    }

    // 3. ACP handshake
    if agy_ready && probe_acp {
        match probe_acp_handshake(&engine_info.path) {
            Ok(ms) => checks.push(json!({
                "id": "acp",
                "label": "Antigravity ACP server",
                "core": false,
                "status": "ok",
                "detail": format!("Answered in {:.1} s", (ms as f64) / 1000.0),
                "fix": null
            })),
            Err(e) => checks.push(json!({
                "id": "acp",
                "label": "Antigravity ACP server",
                "core": false,
                "status": "warn",
                "detail": format!("Sessions on ACP fall back to -p ({e})"),
                "fix": null
            })),
        }
    }

    // 4. Sign-in / quota check (core)
    let active_cred = crate::accounts::inspect_active_cred(crate::accounts::AGY_CRED_TARGET);
    let quota = crate::quota::fetch_agy_quota(&engine_info.path, false);
    let quota_ok = quota.get("available").and_then(|v| v.as_bool()).unwrap_or(false);
    if active_cred.is_some() || quota_ok {
        let email_part = active_cred
            .as_ref()
            .map(|c| c.email.as_str())
            .unwrap_or("Signed in");
        let quota_part = quota
            .get("summary")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let detail = if quota_part.is_empty() {
            email_part.to_string()
        } else {
            format!("{email_part} · {quota_part}")
        };
        checks.push(json!({
            "id": "signin",
            "label": "Antigravity sign-in",
            "core": true,
            "status": "ok",
            "detail": detail,
            "fix": null
        }));
    } else {
        checks.push(json!({
            "id": "signin",
            "label": "Antigravity sign-in",
            "core": true,
            "status": "warn",
            "detail": "Sign-in status could not be verified via agy usage.",
            "fix": { "kind": "action", "id": "agy-login", "label": "Sign in via agy…" }
        }));
    }

    // 5. Git (optional)
    if let Some(gv) = probe_cmd_version("git", &["--version"]) {
        checks.push(json!({
            "id": "git",
            "label": "Git",
            "core": false,
            "status": "ok",
            "detail": gv,
            "fix": null
        }));
    } else {
        checks.push(json!({
            "id": "git",
            "label": "Git",
            "core": false,
            "status": "info",
            "detail": "Git not found on PATH (optional).",
            "fix": null
        }));
    }

    // 6. Optional Python (only when a configured CLI work type calls python/py) + Work type rows
    if let Some(rt) = connectors {
        let defs = rt.list_defs();
        let needs_py = defs.iter().any(|d| {
            d.cli.as_ref().map(|c| {
                let lc = c.command.to_ascii_lowercase();
                lc == "python" || lc == "python3" || lc == "py" || lc.ends_with("python.exe")
            }).unwrap_or(false)
        });
        if needs_py {
            if let Some(pv) = probe_cmd_version("python3", &["--version"])
                .or_else(|| probe_cmd_version("python", &["--version"]))
            {
                checks.push(json!({ "id": "python", "label": "Python", "core": false, "status": "ok", "detail": pv, "fix": null }));
            } else {
                checks.push(json!({ "id": "python", "label": "Python", "core": false, "status": "warn", "detail": "Needed by a configured CLI connector.", "fix": null }));
            }
        }
        for d in defs {
            let missing_sec: Vec<String> = d
                .secrets
                .iter()
                .filter(|s| s.required && secrets::fingerprint_for(&d.id, &s.name).is_none())
                .map(|s| s.name.clone())
                .collect();
            let (status, detail, fix) = if !d.enabled {
                ("info", "Disabled".to_string(), json!({ "kind": "connectors", "id": d.id, "label": "Open Connectors" }))
            } else if !missing_sec.is_empty() {
                (
                    "warn",
                    format!("Missing required secret(s): {}", missing_sec.join(", ")),
                    json!({ "kind": "connectors", "id": d.id, "label": "Set secret" }),
                )
            } else {
                ("ok", format!("{} ({} / {}) ready", d.label, d.kind, d.source), Value::Null)
            };
            checks.push(json!({
                "id": format!("work:{}", d.id),
                "label": format!("Connector: {}", d.label),
                "core": false,
                "status": status,
                "detail": detail,
                "fix": fix
            }));
        }
    }

    json!({
        "checks": checks,
        "coreOk": core_ok,
        "engine": engine_info,
        "at": now_epoch_ms()
    })
}

/// Launch interactive `agy acp --login` in a visible console (`ACC-02`).
pub fn launch_agy_login(agy_path: &str) -> Result<Value, String> {
    #[cfg(windows)]
    {
        Command::new("cmd.exe")
            .args(["/c", "start", "Antigravity Sign In", agy_path, "acp", "--login"])
            .spawn()
            .map_err(|e| format!("Could not launch agy login: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        let shell_cmd = format!("'{}' acp --login", agy_path.replace('\'', "'\\''"));
        Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "tell application \"Terminal\"",
                "-e",
                "activate",
                "-e",
                "do script (item 1 of argv)",
                "-e",
                "end tell",
                "-e",
                "end run",
                "--",
                &shell_cmd,
            ])
            .spawn()
            .map_err(|e| format!("Could not launch agy login: {e}"))?;
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        Command::new(agy_path)
            .args(["acp", "--login"])
            .spawn()
            .map_err(|e| format!("Could not launch agy login: {e}"))?;
    }
    Ok(json!({ "launched": true }))
}

/// Manual update check against GitHub-releases-compatible HTTPS `updateUrl` (`UPD-01..03`, `03 §9.7`).
pub fn check_for_updates(update_url: &str, current_version: &str) -> Value {
    let url = update_url.trim();
    if url.is_empty() {
        return json!({
            "configured": false,
            "message": "Updates are not configured",
            "current": current_version,
            "newer": false,
            "canApply": false
        });
    }
    if !url.starts_with("https://") {
        return json!({
            "configured": true,
            "current": current_version,
            "newer": false,
            "canApply": false,
            "error": "Update URL must use https://."
        });
    }

    let curl = if Path::new(r"C:\Windows\System32\curl.exe").is_file() {
        r"C:\Windows\System32\curl.exe"
    } else {
        "curl"
    };
    let fetch_url = if url.contains('?') {
        format!("{url}&per_page=20")
    } else {
        format!("{url}?per_page=20")
    };
    let mut cmd = Command::new(curl);
    cmd.args([
        "-sS",
        "-m",
        "20",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "User-Agent: omega",
        &fetch_url,
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let Ok(out) = cmd.output() else {
        return json!({ "configured": true, "current": current_version, "newer": false, "canApply": false, "error": "unavailable: could not run curl" });
    };
    let Ok(releases) = serde_json::from_slice::<Vec<Value>>(&out.stdout) else {
        return json!({ "configured": true, "current": current_version, "newer": false, "canApply": false, "error": "unavailable: invalid release feed" });
    };
    parse_update_releases(&releases, current_version)
}

/// Parse GitHub-releases-compatible JSON array and require a 64-hex SHA-256 (`UPD-02`, `03 §9.7`).
pub fn parse_update_releases(releases: &[Value], current_version: &str) -> Value {
    let allow_pre = current_version.contains('-');
    let mut best: Option<(Vec<u64>, &Value, String)> = None;
    for rel in releases {
        if rel.get("draft").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        if !allow_pre && rel.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        let tag = rel.get("tag_name").and_then(|v| v.as_str()).unwrap_or("");
        let ver = tag.trim_start_matches('v').to_string();
        let parts = parse_semver_nums(&ver);
        if parts.len() < 3 {
            continue;
        }
        if best.as_ref().map(|b| parts > b.0).unwrap_or(true) {
            best = Some((parts, rel, ver));
        }
    }

    let Some((best_nums, rel, latest)) = best else {
        return json!({ "configured": true, "current": current_version, "newer": false, "canApply": false });
    };
    let cur_nums = parse_semver_nums(current_version);
    let newer = best_nums > cur_nums;
    let asset_name = format!("OmegaAgent-v{latest}-win-x64.zip");
    let asset_url = rel
        .get("assets")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(asset_name.as_str()))
        })
        .and_then(|a| a.get("browser_download_url").and_then(|u| u.as_str()))
        .map(String::from);

    let notes = rel.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let sha = extract_sha256_for_asset(notes, &asset_name);
    let can_apply = newer && asset_url.is_some() && sha.is_some();
    let apply_blocked = if newer && asset_url.is_some() && sha.is_none() {
        Some(format!("The release does not publish a SHA-256 for {asset_name}."))
    } else {
        None
    };

    json!({
        "configured": true,
        "current": current_version,
        "latest": latest,
        "newer": newer,
        "asset": asset_name,
        "url": asset_url,
        "sha256": sha,
        "canApply": can_apply,
        "applyBlocked": apply_blocked,
        "checkedAt": now_epoch_ms()
    })
}

fn parse_semver_nums(ver: &str) -> Vec<u64> {
    ver.split('-')
        .next()
        .unwrap_or("")
        .split('.')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect()
}

fn extract_sha256_for_asset(notes: &str, asset_name: &str) -> Option<String> {
    for line in notes.lines() {
        if !line.contains(asset_name) {
            continue;
        }
        for tok in line.split(|c: char| !c.is_ascii_hexdigit()) {
            if tok.len() == 64 {
                return Some(tok.to_ascii_lowercase());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_01_upd_01_03_doctor_webview2_and_update_sha_gate() {
        let off = check_for_updates("", "1.0.0");
        assert_eq!(off["configured"], false);
        assert_eq!(off["message"], "Updates are not configured");

        let sha = "a".repeat(64);
        let rel_with_sha = vec![json!({
            "tag_name": "v1.2.0",
            "draft": false,
            "prerelease": false,
            "body": format!("| `OmegaAgent-v1.2.0-win-x64.zip` | 8 MB | `{sha}` |"),
            "assets": [{ "name": "OmegaAgent-v1.2.0-win-x64.zip", "browser_download_url": "https://example.test/v1.2.0.zip" }]
        })];
        let r1 = parse_update_releases(&rel_with_sha, "1.0.0");
        assert_eq!(r1["newer"], true);
        assert_eq!(r1["canApply"], true);
        assert_eq!(r1["sha256"], sha);

        // Missing SHA-256 blocks apply
        let rel_no_sha = vec![json!({
            "tag_name": "v1.2.0",
            "draft": false,
            "prerelease": false,
            "body": "No hash here",
            "assets": [{ "name": "OmegaAgent-v1.2.0-win-x64.zip", "browser_download_url": "https://example.test/v1.2.0.zip" }]
        })];
        let r2 = parse_update_releases(&rel_no_sha, "1.0.0");
        assert_eq!(r2["newer"], true);
        assert_eq!(r2["canApply"], false);
        assert!(r2["applyBlocked"].as_str().unwrap().contains("SHA-256"));
    }
}
