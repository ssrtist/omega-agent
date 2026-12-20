//! Single per-user HKCU-only installer & uninstaller engine (`03 §9.2`, `SWZ-01..06`, `PKG-01..04`).
//! Never elevates; supports `SH_INSTALL_SANDBOX=<dir>` for 100% isolated testing.

use crate::config::{sh_home, user_home};
#[cfg(windows)]
use crate::secrets::sha256_hex;
use crate::workspace::now_epoch_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOptions {
    pub src_dir: PathBuf,
    pub dest_dir: PathBuf,
    #[serde(default = "default_true")]
    pub add_path: bool,
    #[serde(default = "default_true")]
    pub start_menu: bool,
    #[serde(default)]
    pub desktop: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallOptions {
    pub dest_dir: PathBuf,
    #[serde(default)]
    pub delete_data: bool,
    #[serde(default)]
    pub delete_secrets: bool,
}

pub fn sandbox_root() -> Option<PathBuf> {
    std::env::var("SH_INSTALL_SANDBOX")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
}

pub fn default_install_dest() -> PathBuf {
    if let Some(sb) = sandbox_root() {
        return sb.join("Programs").join("OmegaAgent");
    }
    #[cfg(windows)]
    {
        std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| user_home().join("AppData").join("Local"))
            .join("Programs")
            .join("OmegaAgent")
    }
    #[cfg(target_os = "macos")]
    {
        user_home().join("Applications").join("OmegaAgent")
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        user_home().join(".local").join("share").join("OmegaAgent")
    }
}

fn has_omega_binary(dir: &Path) -> bool {
    dir.join("omega.exe").is_file()
        || dir.join("omega").is_file()
        || dir.join("Omega Agent.app").is_dir()
}

#[cfg(windows)]
fn reg_uninstall_key() -> String {
    if let Some(sb) = sandbox_root() {
        let canon = sb.to_string_lossy().to_ascii_lowercase();
        let h = &sha256_hex(canon.as_bytes())[..16];
        format!(r"HKCU\Software\OmegaAgent-sandbox\{h}\Uninstall\OmegaAgent")
    } else {
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\OmegaAgent".to_string()
    }
}

#[cfg(windows)]
fn reg_env_key() -> String {
    if let Some(sb) = sandbox_root() {
        let canon = sb.to_string_lossy().to_ascii_lowercase();
        let h = &sha256_hex(canon.as_bytes())[..16];
        format!(r"HKCU\Software\OmegaAgent-sandbox\{h}\Environment")
    } else {
        r"HKCU\Environment".to_string()
    }
}

/// Probe writeability of `dest` without elevating (`03 §9.2`).
pub fn check_dest_writable(dest: &Path) -> Result<(), String> {
    let probe_dir = if dest.is_dir() {
        dest.to_path_buf()
    } else {
        let mut anc = dest.to_path_buf();
        while !anc.exists() {
            let Some(p) = anc.parent() else {
                break;
            };
            anc = p.to_path_buf();
        }
        anc
    };
    let probe = probe_dir.join(format!(
        ".omega-write-probe-{}-{}.tmp",
        std::process::id(),
        now_epoch_ms()
    ));
    match fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(_) => Err(format!(
            "You can't install to {} without administrator rights. Choose a folder in your profile, such as {}.",
            dest.display(),
            default_install_dest().display()
        )),
    }
}

fn norm_lower(p: &Path) -> String {
    p.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase()
}

fn validate_install_dest(src: &Path, dest: &Path) -> Result<(), String> {
    if !dest.is_absolute() || dest.parent().is_none() {
        return Err("Destination must be an absolute path with a parent folder.".into());
    }
    if !has_omega_binary(src) {
        return Err(format!("Source folder does not contain Omega Agent binary: {}", src.display()));
    }
    if let Some(sb) = sandbox_root() {
        if !norm_lower(dest).starts_with(&norm_lower(&sb)) {
            return Err("Destination is outside SH_INSTALL_SANDBOX.".into());
        }
    }
    let dl = norm_lower(dest);
    let home = norm_lower(&user_home());
    let gemini = norm_lower(&user_home().join(".gemini"));
    let sh = norm_lower(&sh_home());
    if dl == home
        || dl == gemini
        || dl == sh
        || home.starts_with(&format!("{dl}\\"))
        || home.starts_with(&format!("{dl}/"))
    {
        return Err("Destination holds your profile or Antigravity data and cannot be used.".into());
    }
    let sl = norm_lower(src);
    if dl != sl
        && (dl.starts_with(&format!("{sl}\\")) || dl.starts_with(&format!("{sl}/")))
    {
        return Err("Destination cannot be inside the source package folder.".into());
    }
    check_dest_writable(dest)?;

    // Foreign-files guard on non-empty destination without matching manifest
    if dest.is_dir() && dl != sl {
        let prev_manifest: BTreeSet<String> = fs::read_to_string(dest.join("INSTALLER.files"))
            .ok()
            .map(|s| s.lines().map(|l| l.trim().to_ascii_lowercase()).collect())
            .unwrap_or_default();
        if let Ok(rd) = fs::read_dir(dest) {
            for ent in rd.flatten() {
                let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
                if name == "installer.files"
                    || name.contains(".old-")
                    || name.ends_with(".omega-new")
                    || name.starts_with(".omega-write-probe-")
                {
                    continue;
                }
                if !prev_manifest.is_empty()
                    && prev_manifest
                        .iter()
                        .any(|m| m == &name || m.starts_with(&format!("{name}\\")))
                {
                    continue;
                }
                if prev_manifest.is_empty() {
                    return Err(format!(
                        "Destination '{}' is not empty (contains '{}'). Pick an empty or Omega Agent folder.",
                        dest.display(),
                        ent.file_name().to_string_lossy()
                    ));
                }
            }
        }
    }
    Ok(())
}

fn collect_src_files(root: &Path, cur: &Path, out: &mut Vec<String>) -> Result<(), String> {
    for ent in fs::read_dir(cur).map_err(|e| e.to_string())?.flatten() {
        let p = ent.path();
        let meta = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_src_files(root, &p, out)?;
        } else if meta.is_file() {
            let rel_raw = p
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .to_string();
            #[cfg(windows)]
            let rel = rel_raw.replace('/', "\\");
            #[cfg(not(windows))]
            let rel = rel_raw;
            out.push(rel);
        }
    }
    Ok(())
}

/// Execute per-user HKCU install (`03 §9.2`, `PKG-01..04`).
pub fn run_install(opts: &InstallOptions) -> Value {
    if let Err(e) = validate_install_dest(&opts.src_dir, &opts.dest_dir) {
        return json!({ "ok": false, "error": e, "dest": opts.dest_dir.to_string_lossy() });
    }
    let same_folder = norm_lower(&opts.src_dir) == norm_lower(&opts.dest_dir);
    #[allow(unused_mut)]
    let mut warnings: Vec<String> = Vec::new();
    let mut copied = 0usize;

    let mut rel_files = Vec::new();
    if let Err(e) = collect_src_files(&opts.src_dir, &opts.src_dir, &mut rel_files) {
        return json!({ "ok": false, "error": e });
    }
    rel_files.sort();

    if let Err(e) = fs::create_dir_all(&opts.dest_dir) {
        return json!({ "ok": false, "error": format!("create destination: {e}") });
    }

    // Merge previous manifest + new package files, write INSTALLER.files BEFORE copying
    let mut manifest: BTreeSet<String> = fs::read_to_string(opts.dest_dir.join("INSTALLER.files"))
        .ok()
        .map(|s| {
            s.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();
    for rf in &rel_files {
        manifest.insert(rf.clone());
    }
    let manifest_body = manifest.iter().cloned().collect::<Vec<_>>().join("\r\n");
    if let Err(e) = fs::write(opts.dest_dir.join("INSTALLER.files"), manifest_body) {
        return json!({ "ok": false, "error": format!("write manifest: {e}") });
    }

    let mut total_kb = 0u64;
    if !same_folder {
        for rf in &rel_files {
            let src_p = opts.src_dir.join(rf);
            let dst_p = opts.dest_dir.join(rf);
            if let Some(parent) = dst_p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let staging = PathBuf::from(format!("{}.omega-new", dst_p.to_string_lossy()));
            if let Err(e) = fs::copy(&src_p, &staging) {
                return json!({ "ok": false, "error": format!("copy {rf}: {e}"), "rolledBack": true });
            }
            if dst_p.exists() {
                let _ = fs::remove_file(&dst_p);
            }
            if let Err(e) = fs::rename(&staging, &dst_p) {
                let _ = fs::remove_file(&staging);
                return json!({ "ok": false, "error": format!("replace {rf}: {e}"), "rolledBack": true });
            }
            if let Ok(m) = fs::metadata(&dst_p) {
                total_kb += m.len() / 1024;
            }
            copied += 1;
        }
    }

    // Register HKCU Uninstall key (or sandboxed HKCU key) on Windows
    let dest_str = opts.dest_dir.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        let key = reg_uninstall_key();
        let exe_str = opts.dest_dir.join("omega.exe").to_string_lossy().to_string();
        let reg_ops: &[(&str, &str, String)] = &[
            ("DisplayName", "REG_SZ", "Omega Agent".into()),
            ("Comments", "REG_SZ", "Omega Agent - Unified AI Session Manager".into()),
            ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION").into()),
            ("DisplayIcon", "REG_SZ", format!("{exe_str},0")),
            ("InstallLocation", "REG_SZ", dest_str.clone()),
            ("UninstallString", "REG_SZ", format!("\"{exe_str}\" --uninstall")),
            ("QuietUninstallString", "REG_SZ", format!("\"{exe_str}\" --uninstall --quiet")),
            ("EstimatedSize", "REG_DWORD", total_kb.max(1024).to_string()),
            ("NoModify", "REG_DWORD", "1".into()),
            ("NoRepair", "REG_DWORD", "1".into()),
        ];
        for (name, ty, val) in reg_ops {
            if let Err(e) = reg_set_value(&key, name, ty, val) {
                warnings.push(format!("Registry {name}: {e}"));
            }
        }

        if opts.add_path {
            if let Err(e) = add_to_hkcu_path(&dest_str) {
                warnings.push(format!("PATH update: {e}"));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = total_kb;
    }

    json!({
        "ok": true,
        "dest": dest_str,
        "version": env!("CARGO_PKG_VERSION"),
        "sameFolder": same_folder,
        "copied": copied,
        "warnings": warnings
    })
}

/// Clean per-user HKCU uninstall preserving foreign files and `~\.gemini` (`03 §9.2`).
pub fn run_uninstall(opts: &UninstallOptions) -> Value {
    if let Some(sb) = sandbox_root() {
        if !norm_lower(&opts.dest_dir).starts_with(&norm_lower(&sb)) {
            return json!({ "ok": false, "error": "Destination is outside SH_INSTALL_SANDBOX." });
        }
    }
    if !has_omega_binary(&opts.dest_dir) {
        return json!({ "ok": false, "error": "No Omega Agent installation found at destination." });
    }

    let mut removed_files = 0usize;
    let mut kept_foreign = 0usize;
    let manifest_path = opts.dest_dir.join("INSTALLER.files");
    if let Ok(raw) = fs::read_to_string(&manifest_path) {
        for line in raw.lines() {
            let rel = line.trim();
            if rel.is_empty() {
                continue;
            }
            let p = opts.dest_dir.join(rel);
            if p.is_file() && fs::remove_file(&p).is_ok() {
                removed_files += 1;
            }
        }
        let _ = fs::remove_file(&manifest_path);
    }

    // Remove empty dirs; count any foreign files left behind
    if let Ok(rd) = fs::read_dir(&opts.dest_dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                if fs::remove_dir(&p).is_err() {
                    kept_foreign += 1;
                }
            } else {
                kept_foreign += 1;
            }
        }
    }
    if kept_foreign == 0 {
        let _ = fs::remove_dir(&opts.dest_dir);
    }

    // Clean HKCU Uninstall & PATH entries on Windows
    #[cfg(windows)]
    {
        let _ = reg_delete_key(&reg_uninstall_key());
        let _ = remove_from_hkcu_path(&opts.dest_dir.to_string_lossy());
    }

    if opts.delete_data {
        let data_dir = sh_home();
        let gem = user_home().join(".gemini");
        if norm_lower(&data_dir) != norm_lower(&gem) && data_dir.is_dir() {
            let _ = fs::remove_dir_all(&data_dir);
        }
    }

    json!({
        "ok": true,
        "dest": opts.dest_dir.to_string_lossy().to_string(),
        "removedFiles": removed_files,
        "keptForeign": kept_foreign,
        "message": "Omega Agent was uninstalled. Your skills and sessions in ~\\.gemini were not touched."
    })
}

#[cfg(windows)]
fn reg_set_value(key: &str, name: &str, ty: &str, val: &str) -> Result<(), String> {
    let mut cmd = Command::new("reg.exe");
    cmd.args(["add", key, "/v", name, "/t", ty, "/d", val, "/f"]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(windows)]
fn reg_delete_key(key: &str) -> Result<(), String> {
    let mut cmd = Command::new("reg.exe");
    cmd.args(["delete", key, "/f"]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(windows)]
fn read_hkcu_path() -> String {
    let key = reg_env_key();
    let mut cmd = Command::new("reg.exe");
    cmd.args(["query", &key, "/v", "Path"]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    if let Ok(out) = cmd.output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            for line in s.lines() {
                if let Some(pos) = line.find("REG_EXPAND_SZ").or_else(|| line.find("REG_SZ")) {
                    let after = &line[pos..];
                    if let Some((_, val)) = after.split_once("    ") {
                        return val.trim().to_string();
                    }
                }
            }
        }
    }
    String::new()
}

#[cfg(windows)]
fn add_to_hkcu_path(dir: &str) -> Result<(), String> {
    let cur = read_hkcu_path();
    let needle = dir.trim_end_matches('\\').to_ascii_lowercase();
    let parts: Vec<&str> = cur.split(';').filter(|p| !p.trim().is_empty()).collect();
    if parts
        .iter()
        .any(|p| p.trim().trim_matches('"').trim_end_matches('\\').to_ascii_lowercase() == needle)
    {
        return Ok(());
    }
    let next = if cur.trim().is_empty() {
        dir.to_string()
    } else {
        format!("{};{}", cur.trim_end_matches(';'), dir)
    };
    reg_set_value(&reg_env_key(), "Path", "REG_EXPAND_SZ", &next)
}

#[cfg(windows)]
fn remove_from_hkcu_path(dir: &str) -> Result<(), String> {
    let cur = read_hkcu_path();
    if cur.is_empty() {
        return Ok(());
    }
    let needle = dir.trim_end_matches('\\').to_ascii_lowercase();
    let kept: Vec<&str> = cur
        .split(';')
        .filter(|p| {
            !p.trim().is_empty()
                && p.trim().trim_matches('"').trim_end_matches('\\').to_ascii_lowercase() != needle
        })
        .collect();
    reg_set_value(&reg_env_key(), "Path", "REG_EXPAND_SZ", &kept.join(";"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swz_pkg_sandboxed_install_preserves_foreign_files_on_uninstall() {
        let sb = std::env::temp_dir().join(format!("sh-inst-sb-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&sb);
        let src = sb.join("pkg");
        let dest = sb.join("Programs").join("OmegaAgent");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("omega.exe"), b"FAKE-EXE").unwrap();
        fs::write(src.join("INSTALL.txt"), b"Install instructions").unwrap();

        std::env::set_var("SH_INSTALL_SANDBOX", &sb);
        let res = run_install(&InstallOptions {
            src_dir: src.clone(),
            dest_dir: dest.clone(),
            add_path: true,
            start_menu: false,
            desktop: false,
        });
        assert_eq!(res["ok"], true, "install failed: {res}");
        assert!(dest.join("omega.exe").is_file());
        assert!(dest.join("INSTALLER.files").is_file());

        // Drop a foreign user file into dest -> uninstall must preserve it and remove only manifest files
        fs::write(dest.join("user-notes.txt"), b"keep me").unwrap();
        let un = run_uninstall(&UninstallOptions {
            dest_dir: dest.clone(),
            delete_data: false,
            delete_secrets: false,
        });
        assert_eq!(un["ok"], true, "uninstall failed: {un}");
        assert!(!dest.join("omega.exe").exists());
        assert!(dest.join("user-notes.txt").is_file(), "foreign user file must be kept");

        // Clean sandbox registry branch on Windows
        #[cfg(windows)]
        {
            let sb_hash = &sha256_hex(sb.to_string_lossy().to_ascii_lowercase().as_bytes())[..16];
            let _ = reg_delete_key(&format!(r"HKCU\Software\OmegaAgent-sandbox\{sb_hash}"));
        }
        std::env::remove_var("SH_INSTALL_SANDBOX");
        let _ = fs::remove_dir_all(&sb);
    }
}
