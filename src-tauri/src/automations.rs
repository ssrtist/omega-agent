//! Automations storage, schedule/chain management, and run history (`AUT-01..11`).

use crate::config::atomic_write_json;
use crate::workspace::now_epoch_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationRunRecord {
    pub at: u64,
    pub status: String, // ok | error | running
    pub summary: String,
    #[serde(default)]
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationDef {
    pub id: String,
    pub name: String,
    /// `manual` | `interval` | `daily` | `chain`
    pub trigger: String,
    pub prompt: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_policy")]
    pub policy: String,
    #[serde(default)]
    pub interval_minutes: u32,
    #[serde(default)]
    pub daily_time: String,
    #[serde(default)]
    pub chain_from_session: String,
    #[serde(default)]
    pub target_session: String,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub last_run_at: u64,
    #[serde(default)]
    pub history: Vec<AutomationRunRecord>,
}

fn default_policy() -> String {
    "allow-all".to_string()
}

pub fn automations_path(workspace: &Path) -> PathBuf {
    workspace.join(".simple-harness").join("automations.json")
}

pub fn list_automations(workspace: &Path) -> Vec<AutomationDef> {
    let p = automations_path(workspace);
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<AutomationDef>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_automations(workspace: &Path, items: &[AutomationDef]) -> Result<(), String> {
    let val = serde_json::to_value(items).map_err(|e| format!("encode automations: {e}"))?;
    atomic_write_json(&automations_path(workspace), &val)
}

pub fn upsert_automation(workspace: &Path, mut item: AutomationDef) -> Result<Vec<AutomationDef>, String> {
    if item.name.trim().is_empty() {
        return Err("Automation name is required.".into());
    }
    if item.prompt.trim().is_empty() {
        return Err("Automation prompt is required.".into());
    }
    if item.id.trim().is_empty() {
        item.id = format!("auto-{}", now_epoch_ms());
    }
    let mut all = list_automations(workspace);
    if let Some(pos) = all.iter().position(|a| a.id == item.id) {
        all[pos] = item;
    } else {
        all.push(item);
    }
    save_automations(workspace, &all)?;
    Ok(all)
}

pub fn delete_automation(workspace: &Path, id: &str) -> Result<Vec<AutomationDef>, String> {
    let mut all = list_automations(workspace);
    all.retain(|a| a.id != id);
    save_automations(workspace, &all)?;
    Ok(all)
}

pub fn set_all_paused(workspace: &Path, paused: bool) -> Result<Vec<AutomationDef>, String> {
    let mut all = list_automations(workspace);
    for a in &mut all {
        a.paused = paused;
    }
    save_automations(workspace, &all)?;
    Ok(all)
}

pub fn record_run(
    workspace: &Path,
    id: &str,
    status: &str,
    summary: &str,
    session_id: &str,
) -> Result<Vec<AutomationDef>, String> {
    let mut all = list_automations(workspace);
    let now = now_epoch_ms();
    if let Some(a) = all.iter_mut().find(|x| x.id == id) {
        a.last_run_at = now;
        a.history.insert(
            0,
            AutomationRunRecord {
                at: now,
                status: status.to_string(),
                summary: summary.chars().take(240).collect(),
                session_id: session_id.to_string(),
            },
        );
        a.history.truncate(20);
        save_automations(workspace, &all)?;
    }
    Ok(all)
}

pub fn automations_to_json(items: &[AutomationDef]) -> Value {
    serde_json::to_value(items).unwrap_or_else(|_| json!([]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aut_01_to_11_crud_pause_resume_and_history() {
        let ws = std::env::temp_dir().join(format!("sh-auto-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&ws);
        fs::create_dir_all(ws.join(".simple-harness")).unwrap();

        let a = AutomationDef {
            id: String::new(),
            name: "Daily summary".into(),
            trigger: "interval".into(),
            prompt: "Summarize git status".into(),
            cwd: ws.to_string_lossy().to_string(),
            model: "auto".into(),
            policy: "read-only".into(),
            interval_minutes: 60,
            daily_time: String::new(),
            chain_from_session: String::new(),
            target_session: String::new(),
            paused: false,
            last_run_at: 0,
            history: vec![],
        };
        let list = upsert_automation(&ws, a).unwrap();
        assert_eq!(list.len(), 1);
        let id = list[0].id.clone();

        let paused = set_all_paused(&ws, true).unwrap();
        assert!(paused[0].paused);
        let resumed = set_all_paused(&ws, false).unwrap();
        assert!(!resumed[0].paused);

        let rec = record_run(&ws, &id, "ok", "All clean", "s-1").unwrap();
        assert_eq!(rec[0].history.len(), 1);

        let after_del = delete_automation(&ws, &id).unwrap();
        assert!(after_del.is_empty());

        let _ = fs::remove_dir_all(&ws);
    }
}
