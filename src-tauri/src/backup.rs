//! Backup & Restore state (`03 §9.9`, `BAK-01..02`, `WC-08`).
//!
//! Excludes `EBWebView`, `acp`, `cache` (except `cache\work\` when `includeWorkCaches` is ticked —
//! files remain DPAPI-encrypted `WC-08`), `e2e-shots`, `asks`, `tmp`, `.old`/`.bak`, `.tmp`, `.lock`, `instance.json`.

use crate::config::user_home;
use crate::workspace::now_epoch_ms;
use crate::zipread::{read_zip_entries_at, write_store_zip};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const EXCLUDED_TOP_DIRS: &[&str] = &["EBWebView", "acp", "e2e-shots", "asks", "tmp"];

fn should_include_rel(rel_posix: &str, include_work_caches: bool) -> bool {
    let parts: Vec<&str> = rel_posix.split('/').collect();
    if parts.is_empty() {
        return false;
    }
    let first = parts[0];
    if EXCLUDED_TOP_DIRS.iter().any(|d| d.eq_ignore_ascii_case(first)) {
        return false;
    }
    if first.eq_ignore_ascii_case("cache") {
        // WC-08: cache\work\ excluded unless includeWorkCaches is ticked; all other cache\ always excluded
        if include_work_caches && parts.len() >= 2 && parts[1].eq_ignore_ascii_case("work") {
            return true;
        }
        return false;
    }
    let low = rel_posix.to_ascii_lowercase();
    if low.contains(".old")
        || low.contains(".bak")
        || low.ends_with(".tmp")
        || low.ends_with(".lock")
        || low == "instance.json"
        || low.ends_with("/instance.json")
    {
        return false;
    }
    true
}

fn collect_backup_files(
    root: &Path,
    cur: &Path,
    include_work_caches: bool,
    out: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), String> {
    let Ok(rd) = fs::read_dir(cur) else {
        return Ok(());
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let rel = p
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if meta.is_dir() {
            let first = rel.split('/').next().unwrap_or("");
            if EXCLUDED_TOP_DIRS.iter().any(|d| d.eq_ignore_ascii_case(first)) {
                continue;
            }
            if first.eq_ignore_ascii_case("cache") && !include_work_caches {
                continue;
            }
            collect_backup_files(root, &p, include_work_caches, out)?;
        } else if meta.is_file() && should_include_rel(&rel, include_work_caches) {
            if let Ok(bytes) = fs::read(&p) {
                out.push((format!(".simple-harness/{rel}"), bytes));
            }
        }
    }
    Ok(())
}

/// Create a backup ZIP of `<shHome>` (`BAK-01`, `WC-08`).
pub fn state_backup(
    sh_home: &Path,
    out_path: Option<&Path>,
    include_work_caches: bool,
) -> Result<Value, String> {
    let target = match out_path {
        Some(p) => p.to_path_buf(),
        None => user_home().join(format!("simple-harness-backup-{}.zip", now_epoch_ms())),
    };
    if !target
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".zip")
    {
        return Err("Backup target path must end with .zip.".into());
    }
    if target.starts_with(sh_home) {
        return Err("Backup target cannot be inside the Simple Harness home folder.".into());
    }

    let mut entries = Vec::new();
    collect_backup_files(sh_home, sh_home, include_work_caches, &mut entries)?;
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let part = PathBuf::from(format!("{}.part", target.to_string_lossy()));
    let bytes = write_store_zip(&part, &entries)?;
    if target.exists() {
        let _ = fs::remove_file(&target);
    }
    fs::rename(&part, &target).map_err(|e| format!("finalize backup zip: {e}"))?;

    Ok(json!({
        "ok": true,
        "path": target.to_string_lossy().to_string(),
        "files": entries.len(),
        "bytes": bytes,
        "includeWorkCaches": include_work_caches
    }))
}

/// Restore `<shHome>` from a backup ZIP after writing a safety pre-restore backup (`BAK-02`).
pub fn state_restore(sh_home: &Path, archive: &Path) -> Result<Value, String> {
    if !archive.is_file() {
        return Err(format!("Backup archive not found: {}", archive.display()));
    }
    let entries = read_zip_entries_at(archive, 0, None)?;
    let mut has_core_json = false;
    for (info, _) in &entries {
        if !info.name.starts_with(".simple-harness/") {
            return Err(format!(
                "Archive entry '{}' is outside '.simple-harness/'.",
                info.name
            ));
        }
        if info.name == ".simple-harness/config.json" || info.name == ".simple-harness/global.json" {
            has_core_json = true;
        }
    }
    if !has_core_json {
        return Err("Archive does not contain config.json or global.json.".into());
    }

    let parent = sh_home.parent().unwrap_or(sh_home);
    let stamp = now_epoch_ms();
    let guard_zip = parent.join(format!("harness-pre-restore-{stamp}.zip"));
    if sh_home.is_dir() {
        let _ = state_backup(sh_home, Some(&guard_zip), false);
    }

    let stage = parent.join(format!(".harness-restore-{stamp}"));
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    for (info, data) in &entries {
        let rel = info
            .name
            .strip_prefix(".simple-harness/")
            .unwrap_or(&info.name);
        let dest = stage.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(p) = dest.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::write(&dest, data).map_err(|e| e.to_string())?;
    }

    fs::create_dir_all(sh_home).map_err(|e| e.to_string())?;
    copy_dir_overwrite(&stage, sh_home)?;
    let _ = fs::remove_dir_all(&stage);

    Ok(json!({
        "restored": true,
        "guard": guard_zip.to_string_lossy().to_string(),
        "files": entries.len()
    }))
}

fn copy_dir_overwrite(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for ent in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = ent.path();
        let target = dst.join(ent.file_name());
        if p.is_dir() {
            copy_dir_overwrite(&p, &target)?;
        } else if p.is_file() {
            fs::copy(&p, &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workcache;

    #[test]
    fn bak_01_02_wc_08_backup_excludes_work_cache_by_default_and_includes_encrypted_when_ticked() {
        let root = std::env::temp_dir().join(format!("sh-bak-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join(".simple-harness");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("config.json"), b"{\"agyPath\":\"agy\"}").unwrap();
        fs::write(home.join("global.json"), b"{\"theme\":\"dark\"}").unwrap();
        fs::write(home.join("instance.json"), b"{\"pid\":1}").unwrap();
        workcache::write_entry(&home, "team-mail", "m-1", "email", false, &json!({"subject": "SecretSubject"}), 30, 200, None).unwrap();

        // WC-08 default: work cache excluded
        let z_default = root.join("bak-default.zip");
        let r1 = state_backup(&home, Some(&z_default), false).unwrap();
        assert_eq!(r1["ok"], true);
        let e1 = read_zip_entries_at(&z_default, 0, None).unwrap();
        assert!(!e1.iter().any(|(i, _)| i.name.contains("cache/work/")));
        assert!(!e1.iter().any(|(i, _)| i.name.ends_with("instance.json")));

        // WC-08 ticked: work cache included, still DPAPI-encrypted (no plaintext SecretSubject)
        let z_with = root.join("bak-with-cache.zip");
        let r2 = state_backup(&home, Some(&z_with), true).unwrap();
        assert_eq!(r2["ok"], true);
        let e2 = read_zip_entries_at(&z_with, 0, None).unwrap();
        assert!(e2.iter().any(|(i, _)| i.name.contains("cache/work/team-mail/") && i.name.ends_with(".json.enc")));
        for (_, data) in &e2 {
            assert!(!String::from_utf8_lossy(data).contains("SecretSubject"));
        }

        // Restore into a second home
        let home2 = root.join("restored-home");
        let res = state_restore(&home2, &z_default).unwrap();
        assert_eq!(res["restored"], true);
        assert!(home2.join("global.json").is_file());

        let _ = fs::remove_dir_all(&root);
    }
}
