//! Built-in Work sections: Git repos (`GIT-01`) and My items (`MYI-01..07`).

use crate::config::{load_global_at, save_global_at};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRepoRow {
    pub id: String,
    pub name: String,
    pub path: String,
    pub branch: String,
    pub dirty: usize,
    pub last_commit: String,
    pub last_when: String,
}

fn run_git_short(dir: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Scan `repo_roots` (plus current workspace) up to depth 2 for Git repositories (`GIT-01`).
pub fn list_git_repos(workspace: &Path, repo_roots: &[String]) -> Vec<GitRepoRow> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut seen = HashSet::new();

    let mut check_root = |root: &Path| {
        if !root.is_dir() {
            return;
        }
        if root.join(".git").exists() {
            let key = root.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                candidates.push(root.to_path_buf());
            }
            return;
        }
        if let Ok(rd) = fs::read_dir(root) {
            for ent in rd.flatten().take(60) {
                let p = ent.path();
                if p.is_dir() && p.join(".git").exists() {
                    let key = p.to_string_lossy().to_ascii_lowercase();
                    if seen.insert(key) {
                        candidates.push(p);
                    }
                }
            }
        }
    };

    check_root(workspace);
    for r in repo_roots {
        let p = crate::config::expand_tilde(r);
        check_root(&p);
    }

    let mut rows = Vec::new();
    for repo in candidates.into_iter().take(40) {
        let name = repo
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("repo")
            .to_string();
        let branch = run_git_short(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
        let status = run_git_short(&repo, &["status", "--porcelain"]);
        let dirty = status.lines().filter(|l| !l.trim().is_empty()).count();
        let log = run_git_short(&repo, &["log", "-1", "--pretty=format:%s|%cr"]);
        let mut sp = log.splitn(2, '|');
        let last_commit = sp.next().unwrap_or("").to_string();
        let last_when = sp.next().unwrap_or("").to_string();
        let path_str = repo.to_string_lossy().to_string();
        rows.push(GitRepoRow {
            id: format!("git:{name}"),
            name,
            path: path_str,
            branch: if branch.is_empty() { "HEAD".into() } else { branch },
            dirty,
            last_commit,
            last_when,
        });
    }
    rows.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    rows
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MyItem {
    pub id: String,
    pub kind: String, // url | file | folder | repo | item | note
    pub title: String,
    pub target: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub added_at: u64,
}

pub fn list_my_items(sh_home: &Path) -> Vec<MyItem> {
    let g = load_global_at(sh_home);
    g.get("myItems")
        .and_then(|v| serde_json::from_value::<Vec<MyItem>>(v.clone()).ok())
        .unwrap_or_default()
}

pub fn save_my_items(sh_home: &Path, items: &[MyItem]) -> Result<Vec<MyItem>, String> {
    let mut g = load_global_at(sh_home);
    if let Some(obj) = g.as_object_mut() {
        obj.insert("myItems".into(), json!(items));
    }
    save_global_at(sh_home, &g)?;
    Ok(items.to_vec())
}

pub fn add_my_item(sh_home: &Path, item: MyItem) -> Result<Vec<MyItem>, String> {
    let mut items = list_my_items(sh_home);
    if let Some(pos) = items
        .iter()
        .position(|x| x.id == item.id || (!item.target.is_empty() && x.target == item.target))
    {
        items[pos] = item;
    } else {
        items.insert(0, item);
    }
    save_my_items(sh_home, &items)
}

pub fn remove_my_item(sh_home: &Path, id: &str) -> Result<Vec<MyItem>, String> {
    let mut items = list_my_items(sh_home);
    items.retain(|x| x.id != id);
    save_my_items(sh_home, &items)
}

pub fn my_items_to_json(items: &[MyItem]) -> Value {
    json!(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn myi_01_07_my_items_crud_persists_in_global_json() {
        let root = std::env::temp_dir().join(format!(
            "sh-myi-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let items = add_my_item(
            &root,
            MyItem {
                id: "m1".into(),
                kind: "url".into(),
                title: "Docs".into(),
                target: "https://example.com".into(),
                note: String::new(),
                pinned: true,
                added_at: 1000,
            },
        )
        .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(list_my_items(&root)[0].title, "Docs");

        let after = remove_my_item(&root, "m1").unwrap();
        assert!(after.is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
