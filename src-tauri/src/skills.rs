//! Skills hub (`SKL-01..07`, `03 §9.10`) & Custom agents (`AGT-01`) integrated with `~\.gemini\skills\`.

use crate::config::user_home;
use crate::workspace::now_epoch_ms;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_SKILL_BYTES: u64 = 50 * 1024 * 1024; // 50 MiB (03 §9.10)
const RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub fn gemini_skills_dir() -> PathBuf {
    user_home().join(".gemini").join("skills")
}

pub fn gemini_skills_backup_dir() -> PathBuf {
    user_home().join(".gemini").join("skills-backup")
}

pub fn is_valid_skill_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 100 || name.starts_with('.') || name.contains("..") {
        return false;
    }
    if RESERVED_NAMES.contains(&name.to_ascii_uppercase().as_str()) {
        return false;
    }
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Parse simple YAML front-matter from `SKILL.md` (`name`, `description`, `version` / `metadata.version`).
pub fn parse_skill_frontmatter(md: &str) -> (String, String, String) {
    let mut name = String::new();
    let mut desc = String::new();
    let mut version = String::new();

    let trimmed = md.trim_start();
    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            let block = &rest[..end];
            for line in block.lines() {
                let l = line.trim();
                if let Some(v) = l.strip_prefix("name:") {
                    name = v.trim().trim_matches(['"', '\'']).to_string();
                } else if let Some(v) = l.strip_prefix("description:") {
                    desc = v.trim().trim_matches(['"', '\'']).to_string();
                } else if let Some(v) = l.strip_prefix("version:") {
                    if version.is_empty() {
                        version = v.trim().trim_matches(['"', '\'']).to_string();
                    }
                }
            }
        }
    }
    (name, desc, version)
}

/// List installed skills from `skills_root` (default `~\.gemini\skills\`) and optional workspace `.agents\skills\` (`SKL-01..02`).
pub fn list_skills(skills_root: &Path, workspace: Option<&Path>) -> Vec<Value> {
    let mut out = Vec::new();
    let mut roots: Vec<(PathBuf, &str)> = vec![(skills_root.to_path_buf(), "global")];
    if let Some(ws) = workspace {
        let ws_skills = ws.join(".agents").join("skills");
        if ws_skills.is_dir() {
            roots.push((ws_skills, "workspace"));
        }
    }

    for (root, scope) in roots {
        let Ok(rd) = fs::read_dir(&root) else {
            continue;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_dir() {
                continue;
            }
            let skill_md = p.join("SKILL.md");
            if !skill_md.is_file() {
                continue;
            }
            let dir_name = ent.file_name().to_string_lossy().to_string();
            let raw = fs::read_to_string(&skill_md).unwrap_or_default();
            let (fm_name, desc, version) = parse_skill_frontmatter(&raw);
            let req_py = p.join("requirements.txt").is_file();
            out.push(json!({
                "id": dir_name,
                "name": if fm_name.is_empty() { dir_name } else { fm_name },
                "description": desc,
                "version": version,
                "scope": scope,
                "path": p.to_string_lossy().to_string(),
                "hasRequirements": req_py
            }));
        }
    }
    out.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase()
            .cmp(&b["name"].as_str().unwrap_or("").to_ascii_lowercase())
    });
    out
}

/// Move an installed skill to `<backup_root>\harness-<epoch>\<name>` instead of deleting (`03 §9.10`, `SKL-04`).
pub fn uninstall_skill(skills_root: &Path, backup_root: &Path, name: &str) -> Result<Value, String> {
    if !is_valid_skill_name(name) {
        return Err("Invalid skill name.".into());
    }
    let src = skills_root.join(name);
    if !src.is_dir() {
        return Err(format!("Skill '{name}' is not installed."));
    }
    let dest_parent = backup_root.join(format!("harness-{}", now_epoch_ms()));
    fs::create_dir_all(&dest_parent).map_err(|e| format!("mkdir backup: {e}"))?;
    let dest = dest_parent.join(name);
    fs::rename(&src, &dest).map_err(|e| format!("move skill to backup: {e}"))?;
    Ok(json!({
        "moved": true,
        "name": name,
        "backupPath": dest.to_string_lossy().to_string()
    }))
}

/// List backed-up skills available for restore (`SKL-04`).
pub fn list_skill_backups(backup_root: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(backup_root) else {
        return out;
    };
    for batch in rd.flatten() {
        let bp = batch.path();
        if !bp.is_dir() {
            continue;
        }
        let batch_name = batch.file_name().to_string_lossy().to_string();
        if let Ok(inner) = fs::read_dir(&bp) {
            for sk in inner.flatten() {
                if sk.path().is_dir() {
                    out.push(json!({
                        "name": sk.file_name().to_string_lossy().to_string(),
                        "batch": batch_name,
                        "path": sk.path().to_string_lossy().to_string()
                    }));
                }
            }
        }
    }
    out
}

/// Restore a backed-up skill back into `skills_root`.
pub fn restore_skill_backup(skills_root: &Path, backup_path: &Path, name: &str) -> Result<Value, String> {
    if !is_valid_skill_name(name) {
        return Err("Invalid skill name.".into());
    }
    if !backup_path.is_dir() {
        return Err("Backup folder not found.".into());
    }
    fs::create_dir_all(skills_root).map_err(|e| format!("mkdir skills: {e}"))?;
    let dest = skills_root.join(name);
    if dest.exists() {
        return Err(format!("Skill '{name}' already exists."));
    }
    fs::rename(backup_path, &dest).map_err(|e| format!("restore skill: {e}"))?;
    Ok(json!({ "restored": true, "name": name, "path": dest.to_string_lossy().to_string() }))
}

/// Inspect a local folder containing a skill or top-level skill subfolders (`03 §9.10`, `SKL-03`).
pub fn inspect_skill_source(source: &Path) -> Result<Vec<Value>, String> {
    if !source.is_dir() {
        return Err("Skill source must be an existing folder.".into());
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if source.join("SKILL.md").is_file() {
        candidates.push(source.to_path_buf());
    } else if let Ok(rd) = fs::read_dir(source) {
        for ent in rd.flatten() {
            if ent.path().is_dir() && ent.path().join("SKILL.md").is_file() {
                candidates.push(ent.path());
            }
        }
    }
    if candidates.is_empty() {
        return Err("No SKILL.md found at top level or in immediate subfolders.".into());
    }

    let mut out = Vec::new();
    for dir in candidates {
        let raw = fs::read_to_string(dir.join("SKILL.md")).unwrap_or_default();
        let (name, desc, version) = parse_skill_frontmatter(&raw);
        let valid_name = is_valid_skill_name(&name);
        let size = dir_size_checked(&dir, MAX_SKILL_BYTES)?;
        let req = dir.join("requirements.txt").is_file();
        out.push(json!({
            "name": name,
            "description": desc,
            "version": version,
            "valid": valid_name && !desc.is_empty(),
            "reason": if !valid_name { "Invalid or missing front-matter 'name'." } else if desc.is_empty() { "Missing front-matter 'description'." } else { "" },
            "path": dir.to_string_lossy().to_string(),
            "bytes": size,
            "needsDeps": if req { json!({ "file": "requirements.txt" }) } else { Value::Null }
        }));
    }
    Ok(out)
}

/// Install a validated skill folder into `skills_root` (`03 §9.10`, `SKL-03`).
pub fn install_skill_from_folder(
    skills_root: &Path,
    backup_root: &Path,
    source_dir: &Path,
    replace: bool,
) -> Result<Value, String> {
    let inspected = inspect_skill_source(source_dir)?;
    let first = inspected.first().ok_or("No skill found.")?;
    if !first["valid"].as_bool().unwrap_or(false) {
        return Err(first["reason"].as_str().unwrap_or("Invalid skill.").to_string());
    }
    let name = first["name"].as_str().ok_or("Missing skill name.")?;
    let src = PathBuf::from(first["path"].as_str().unwrap_or(""));
    fs::create_dir_all(skills_root).map_err(|e| format!("mkdir skills: {e}"))?;
    let dest = skills_root.join(name);
    if dest.exists() {
        if !replace {
            return Err(format!("Skill '{name}' already exists."));
        }
        let _ = uninstall_skill(skills_root, backup_root, name)?;
    }
    copy_dir_safe(&src, &dest)?;
    Ok(json!({
        "installed": true,
        "name": name,
        "path": dest.to_string_lossy().to_string(),
        "needsDeps": first["needsDeps"]
    }))
}

fn dir_size_checked(dir: &Path, cap: u64) -> Result<u64, String> {
    let mut total = 0u64;
    let rd = fs::read_dir(dir).map_err(|e| format!("read dir: {e}"))?;
    for ent in rd.flatten() {
        let meta = fs::symlink_metadata(ent.path()).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err("Symlinks are not allowed inside skill packages.".into());
        }
        if meta.is_dir() {
            total += dir_size_checked(&ent.path(), cap.saturating_sub(total))?;
        } else {
            total += meta.len();
        }
        if total > cap {
            return Err("Skill exceeds 50 MiB limit.".into());
        }
    }
    Ok(total)
}

fn copy_dir_safe(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for ent in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = ent.path();
        let meta = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err("Symlink refused during skill install.".into());
        }
        let target = dst.join(ent.file_name());
        if meta.is_dir() {
            copy_dir_safe(&p, &target)?;
        } else {
            fs::copy(&p, &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// List custom agents discovered under `~\.gemini\agents\` and `<ws>\.agents\` (`AGT-01`).
pub fn list_custom_agents(workspace: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let dirs = [
        (user_home().join(".gemini").join("agents"), "global"),
        (workspace.join(".agents"), "workspace"),
    ];
    for (dir, scope) in dirs {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md") {
                let raw = fs::read_to_string(&p).unwrap_or_default();
                let (name, desc, _) = parse_skill_frontmatter(&raw);
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("agent").to_string();
                out.push(json!({
                    "id": stem,
                    "name": if name.is_empty() { stem } else { name },
                    "description": desc,
                    "scope": scope,
                    "path": p.to_string_lossy().to_string()
                }));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skl_01_to_06_inspect_install_backup_and_restore_skill() {
        let root = std::env::temp_dir().join(format!("sh-skills-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&root);
        let src = root.join("src-skill");
        let installed = root.join("installed");
        let backup = root.join("backup");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("SKILL.md"),
            "---\nname: demo-helper\ndescription: Helps run smoke checks\nversion: 1.2.0\n---\n# Demo\n",
        )
        .unwrap();
        fs::write(src.join("requirements.txt"), "requests==2.32.0\n").unwrap();

        let insp = inspect_skill_source(&src).unwrap();
        assert_eq!(insp[0]["valid"], true);
        assert_eq!(insp[0]["name"], "demo-helper");
        assert_eq!(insp[0]["needsDeps"]["file"], "requirements.txt");

        let res = install_skill_from_folder(&installed, &backup, &src, false).unwrap();
        assert_eq!(res["installed"], true);
        assert_eq!(list_skills(&installed, None).len(), 1);

        // Uninstall moves to backup instead of deleting
        let un = uninstall_skill(&installed, &backup, "demo-helper").unwrap();
        assert_eq!(un["moved"], true);
        assert_eq!(list_skills(&installed, None).len(), 0);
        let baks = list_skill_backups(&backup);
        assert_eq!(baks.len(), 1);

        // Restore brings it back
        restore_skill_backup(&installed, Path::new(baks[0]["path"].as_str().unwrap()), "demo-helper").unwrap();
        assert_eq!(list_skills(&installed, None).len(), 1);

        let _ = fs::remove_dir_all(&root);
    }
}
