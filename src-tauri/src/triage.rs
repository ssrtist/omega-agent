//! Triage ledger (`WRK-11`, `EM-09`), attachment filename & path sanitiser (`§8.7`, `EM-07`),
//! and new-item notification rate-limiter/coalescer (`NT-01..09`, `HOOK-GEN-15..16`).

use crate::config::atomic_write_json;
use crate::workspace::now_epoch_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const MS_PER_DAY: u64 = 86_400_000;
const NOTIFY_WINDOW_MS: u64 = 5 * 60 * 1000; // 5 minutes per type (NT-05)

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Valid triage states (`04 §7.5`, `WRK-11`).
pub const TRIAGE_STATES: &[&str] = &["done", "not-mine", "no-action", "ignore"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageEntry {
    pub state: String,
    pub set_at: u64,
    pub last_seen_at: u64,
    #[serde(default)]
    pub type_removed_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TriageLedger {
    pub v: u32,
    /// Keyed by `<typeId>/<itemId>` (`EM-09`)
    pub entries: HashMap<String, TriageEntry>,
}

pub fn triage_ledger_path(sh_home: &Path) -> PathBuf {
    sh_home.join("triage-ledger.json")
}

pub fn load_triage_ledger(sh_home: &Path) -> TriageLedger {
    let p = triage_ledger_path(sh_home);
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<TriageLedger>(&s).ok())
        .unwrap_or(TriageLedger {
            v: 1,
            entries: HashMap::new(),
        })
}

pub fn save_triage_ledger(sh_home: &Path, ledger: &TriageLedger) -> Result<(), String> {
    let val = serde_json::to_value(ledger).map_err(|e| format!("encode triage: {e}"))?;
    atomic_write_json(&triage_ledger_path(sh_home), &val)
}

pub fn set_triage_state(
    sh_home: &Path,
    type_id: &str,
    item_id: &str,
    state: Option<&str>,
    now_ms: Option<u64>,
) -> Result<TriageLedger, String> {
    let mut ledger = load_triage_ledger(sh_home);
    let key = format!("{type_id}/{item_id}");
    match state {
        None | Some("") | Some("clear") => {
            ledger.entries.remove(&key);
        }
        Some(st) => {
            if !TRIAGE_STATES.contains(&st) {
                return Err(format!("Unsupported triage state '{st}'."));
            }
            let now = now_ms.unwrap_or_else(now_epoch_ms);
            ledger.entries.insert(
                key,
                TriageEntry {
                    state: st.to_string(),
                    set_at: now,
                    last_seen_at: now,
                    type_removed_at: None,
                },
            );
        }
    }
    save_triage_ledger(sh_home, &ledger)?;
    Ok(ledger)
}

/// Prune triage ledger: entries unseen > 90 days removed; entries of removed types > 30 days removed (`WRK-11`, `02 §10.6`).
pub fn prune_triage_ledger(
    sh_home: &Path,
    active_type_ids: &HashSet<String>,
    now_ms: Option<u64>,
) -> Result<TriageLedger, String> {
    let now = now_ms.unwrap_or_else(now_epoch_ms);
    let mut ledger = load_triage_ledger(sh_home);
    let mut changed = false;

    for (k, entry) in ledger.entries.iter_mut() {
        let tid = k.split('/').next().unwrap_or("");
        if !active_type_ids.contains(tid) {
            if entry.type_removed_at.is_none() {
                entry.type_removed_at = Some(now);
                changed = true;
            }
        } else if entry.type_removed_at.is_some() {
            entry.type_removed_at = None;
            changed = true;
        }
    }

    let before = ledger.entries.len();
    ledger.entries.retain(|_, e| {
        if now.saturating_sub(e.last_seen_at) > 90 * MS_PER_DAY {
            return false;
        }
        if let Some(rem) = e.type_removed_at {
            if now.saturating_sub(rem) > 30 * MS_PER_DAY {
                return false;
            }
        }
        true
    });
    if ledger.entries.len() != before || changed {
        save_triage_ledger(sh_home, &ledger)?;
    }
    Ok(ledger)
}

/// Sanitise a connector-supplied attachment filename per `04 §8.7` (`EM-07`, `EM-15`).
pub fn sanitize_attachment_name(raw: &str) -> String {
    let mut cleaned: String = raw
        .chars()
        .filter(|&c| {
            !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                && !c.is_control()
        })
        .collect();
    cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    if cleaned.is_empty() {
        return "attachment".to_string();
    }

    // Split stem & extension to check reserved Windows device names and preserve extension on truncation
    let (stem, ext) = match cleaned.rfind('.') {
        Some(idx) if idx > 0 && cleaned.len() - idx <= 16 => (&cleaned[..idx], &cleaned[idx..]),
        _ => (cleaned.as_str(), ""),
    };
    let stem_upper = stem.to_ascii_uppercase();
    let safe_stem = if WINDOWS_RESERVED_NAMES.contains(&stem_upper.as_str()) {
        format!("_{stem}")
    } else {
        stem.to_string()
    };

    let max_stem = 120usize.saturating_sub(ext.chars().count());
    let truncated_stem: String = safe_stem.chars().take(max_stem.max(1)).collect();
    let out = format!("{truncated_stem}{ext}")
        .trim_end_matches(['.', ' '])
        .to_string();
    if out.is_empty() {
        "attachment".to_string()
    } else {
        out
    }
}

/// Verify a CLI connector's returned attachment path is exactly `{dest}`, regular file (no symlink/junction), and within cap (`04 §8.7`, `EM-07`).
pub fn verify_connector_written_file(
    expected_dest: &Path,
    returned_path: &Path,
    max_bytes: u64,
) -> Result<u64, String> {
    let meta = fs::symlink_metadata(returned_path)
        .map_err(|_| "The connector wrote outside its folder.".to_string())?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("The connector wrote outside its folder.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err("The connector wrote outside its folder.".into());
        }
    }
    let canon_exp = fs::canonicalize(expected_dest)
        .map_err(|_| "The connector wrote outside its folder.".to_string())?;
    let canon_ret = fs::canonicalize(returned_path)
        .map_err(|_| "The connector wrote outside its folder.".to_string())?;
    if canon_exp != canon_ret {
        return Err("The connector wrote outside its folder.".into());
    }
    if meta.len() > max_bytes {
        let mb = max_bytes / (1024 * 1024);
        return Err(format!("The file is larger than {mb} MB."));
    }
    Ok(meta.len())
}

/// Save raw bytes to a target folder without overwriting (`name (1).ext`, `EM-07`, `EM-15`).
pub fn save_attachment_no_overwrite(dest_dir: &Path, raw_name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    fs::create_dir_all(dest_dir).map_err(|e| format!("create downloads dir: {e}"))?;
    let safe = sanitize_attachment_name(raw_name);
    let mut candidate = dest_dir.join(&safe);
    if candidate.exists() {
        let (stem, ext) = match safe.rfind('.') {
            Some(idx) if idx > 0 => (&safe[..idx], &safe[idx..]),
            _ => (safe.as_str(), ""),
        };
        for n in 1..=9999 {
            let c = dest_dir.join(format!("{stem} ({n}){ext}"));
            if !c.exists() {
                candidate = c;
                break;
            }
        }
    }
    fs::write(&candidate, bytes).map_err(|e| format!("save attachment: {e}"))?;
    Ok(candidate)
}

/// Candidate item evaluated by the new-item notification tracker (`NT-01..09`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifyCandidate {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub sender: String,
    #[serde(default)]
    pub unread: bool,
    #[serde(default)]
    pub is_noise: bool,
    #[serde(default)]
    pub is_triaged: bool,
    #[serde(default)]
    pub is_own: bool,
    #[serde(default)]
    pub filter_matched: bool,
}

#[derive(Debug, Clone, Default)]
pub struct TypeNotifyState {
    pub baselined: bool,
    pub seen_ids: HashSet<String>,
    pub last_toast_at: Option<u64>,
    pub pending_unseen: Vec<NotifyCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifyDecision {
    pub emit_toast: bool,
    pub toast_title: String,
    pub toast_body: String,
    pub attention_count: usize,
    pub attention_label: String,
    pub newest_id: Option<String>,
}

/// Stateful per-type new-item notification & rate-limit tracker (`NT-01..09`, `HOOK-GEN-15..16`).
#[derive(Debug, Default)]
pub struct NewItemTracker {
    types: HashMap<String, TypeNotifyState>,
}

impl NewItemTracker {
    pub fn reset_baseline(&mut self, type_id: &str) {
        self.types.remove(type_id);
    }

    pub fn mark_opened(&mut self, type_id: &str) {
        if let Some(st) = self.types.get_mut(type_id) {
            st.pending_unseen.clear();
        }
    }

    /// Evaluate incoming items for a type.
    /// `notify_mode`: `"off"` | `"unread"` | `"all"`.
    pub fn observe(
        &mut self,
        type_id: &str,
        type_label: &str,
        notify_mode: &str,
        master_toast_enabled: bool,
        app_in_front: bool,
        items: &[NotifyCandidate],
        now_ms: u64,
    ) -> NotifyDecision {
        if notify_mode == "off" {
            return NotifyDecision {
                emit_toast: false,
                toast_title: String::new(),
                toast_body: String::new(),
                attention_count: 0,
                attention_label: String::new(),
                newest_id: None,
            };
        }

        let st = self.types.entry(type_id.to_string()).or_default();
        if !st.baselined {
            // NT-01: First read after start/add/enable/edit is a silent baseline
            st.baselined = true;
            for it in items {
                st.seen_ids.insert(it.id.clone());
            }
            return NotifyDecision {
                emit_toast: false,
                toast_title: String::new(),
                toast_body: String::new(),
                attention_count: 0,
                attention_label: String::new(),
                newest_id: None,
            };
        }

        let mut newly_eligible: Vec<NotifyCandidate> = Vec::new();
        for it in items {
            if st.seen_ids.insert(it.id.clone()) {
                // NT-06: triaged, noise, own messages, and notifyFilter mismatches never notify
                if it.is_triaged || it.is_noise || it.is_own || !it.filter_matched {
                    continue;
                }
                if notify_mode == "unread" && !it.unread {
                    continue;
                }
                newly_eligible.push(it.clone());
            }
        }

        for it in &newly_eligible {
            if !st.pending_unseen.iter().any(|p| p.id == it.id) {
                st.pending_unseen.push(it.clone());
            }
        }

        let count = st.pending_unseen.len();
        if count == 0 {
            return NotifyDecision {
                emit_toast: false,
                toast_title: String::new(),
                toast_body: String::new(),
                attention_count: 0,
                attention_label: String::new(),
                newest_id: None,
            };
        }

        let newest = st.pending_unseen.last().cloned().unwrap();
        let attention_label = if count == 1 {
            format!("{type_label} · 1 new item")
        } else {
            format!("{type_label} · {count} new items")
        };

        // NT-04 & NT-06: no toast when app is in front or master switch is off; Attention row still shown
        let rate_limited = st
            .last_toast_at
            .map(|t| now_ms.saturating_sub(t) < NOTIFY_WINDOW_MS)
            .unwrap_or(false);
        let should_toast =
            master_toast_enabled && !app_in_front && !rate_limited && !newly_eligible.is_empty();

        let (toast_title, toast_body) = if should_toast {
            st.last_toast_at = Some(now_ms);
            if count == 1 {
                // NT-02: Single item shows title + sender only (zero preview/body/attachment text)
                let body = if newest.sender.is_empty() {
                    type_label.to_string()
                } else {
                    newest.sender.clone()
                };
                (newest.title.clone(), body)
            } else {
                // NT-03: Multiple new items
                (
                    format!("{count} new items in {type_label}"),
                    format!("Latest: {}", newest.title),
                )
            }
        } else {
            (String::new(), String::new())
        };

        NotifyDecision {
            emit_toast: should_toast,
            toast_title,
            toast_body,
            attention_count: count,
            attention_label,
            newest_id: Some(newest.id),
        }
    }

    /// Flush coalesced toast after the 5-min window ends if items are still unseen (`NT-05`).
    pub fn flush_coalesced(
        &mut self,
        type_id: &str,
        type_label: &str,
        master_toast_enabled: bool,
        app_in_front: bool,
        now_ms: u64,
    ) -> Option<(String, String)> {
        if !master_toast_enabled || app_in_front {
            return None;
        }
        let st = self.types.get_mut(type_id)?;
        if st.pending_unseen.is_empty() {
            return None;
        }
        if let Some(last) = st.last_toast_at {
            if now_ms.saturating_sub(last) < NOTIFY_WINDOW_MS {
                return None;
            }
        }
        st.last_toast_at = Some(now_ms);
        let count = st.pending_unseen.len();
        let newest = st.pending_unseen.last()?;
        if count == 1 {
            Some((
                newest.title.clone(),
                if newest.sender.is_empty() {
                    type_label.to_string()
                } else {
                    newest.sender.clone()
                },
            ))
        } else {
            Some((
                format!("{count} new items in {type_label}"),
                format!("Latest: {}", newest.title),
            ))
        }
    }
}

pub fn triage_to_json(ledger: &TriageLedger) -> Value {
    serde_json::to_value(ledger).unwrap_or_else(|_| json!({ "v": 1, "entries": {} }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrk_11_em_09_triage_ledger_and_retention_pruning() {
        let home = std::env::temp_dir().join(format!("sh-triage-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let t0 = 1_700_000_000_000u64;

        let l = set_triage_state(&home, "team-mail", "m-1", Some("done"), Some(t0)).unwrap();
        assert_eq!(l.entries["team-mail/m-1"].state, "done");
        set_triage_state(&home, "old-type", "x-1", Some("ignore"), Some(t0)).unwrap();

        let mut active = HashSet::new();
        active.insert("team-mail".to_string());

        // Day 1: old-type gets marked removed, still retained
        let l1 = prune_triage_ledger(&home, &active, Some(t0 + 1 * MS_PER_DAY)).unwrap();
        assert!(l1.entries.contains_key("old-type/x-1"));

        // Day 32: old-type (>30d since removal) pruned; team-mail still kept
        let l2 = prune_triage_ledger(&home, &active, Some(t0 + 32 * MS_PER_DAY)).unwrap();
        assert!(!l2.entries.contains_key("old-type/x-1"));
        assert!(l2.entries.contains_key("team-mail/m-1"));

        // Day 92: team-mail/m-1 unseen > 90d pruned
        let l3 = prune_triage_ledger(&home, &active, Some(t0 + 92 * MS_PER_DAY)).unwrap();
        assert!(!l3.entries.contains_key("team-mail/m-1"));

        // Clear removes immediately
        set_triage_state(&home, "team-mail", "m-2", Some("not-mine"), Some(t0)).unwrap();
        let l4 = set_triage_state(&home, "team-mail", "m-2", Some("clear"), Some(t0)).unwrap();
        assert!(!l4.entries.contains_key("team-mail/m-2"));

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn em_07_attachment_sanitiser_and_dest_verification() {
        assert_eq!(sanitize_attachment_name("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_attachment_name("../evil:name?.pdf."), "..evilname.pdf");
        assert_eq!(sanitize_attachment_name("   ...  "), "attachment");

        let dir = std::env::temp_dir().join(format!("sh-att-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p1 = save_attachment_no_overwrite(&dir, "report.pdf", b"hello").unwrap();
        let p2 = save_attachment_no_overwrite(&dir, "report.pdf", b"world").unwrap();
        assert_eq!(p1.file_name().unwrap(), "report.pdf");
        assert_eq!(p2.file_name().unwrap(), "report (1).pdf");

        let outside = dir.join("other.bin");
        fs::write(&outside, b"bad").unwrap();
        assert!(verify_connector_written_file(&p1, &outside, 1024).is_err());
        assert_eq!(verify_connector_written_file(&p1, &p1, 1024).unwrap(), 5);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nt_01_to_06_baseline_single_multi_in_front_rate_limit_and_filters() {
        let mut tr = NewItemTracker::default();
        let t0 = 1_700_000_000_000u64;
        let base = vec![NotifyCandidate {
            id: "m-0".into(),
            title: "Existing".into(),
            sender: "Ada".into(),
            unread: true,
            is_noise: false,
            is_triaged: false,
            is_own: false,
            filter_matched: true,
        }];
        // NT-01: baseline produces no toast, no attention row
        let d0 = tr.observe("mail", "Team mail", "unread", true, false, &base, t0);
        assert!(!d0.emit_toast);
        assert_eq!(d0.attention_count, 0);

        // NT-02: one new unread email while unfocused -> subject + sender toast
        let mut batch1 = base.clone();
        batch1.push(NotifyCandidate {
            id: "m-1".into(),
            title: "Release sign-off".into(),
            sender: "Ada Lovelace".into(),
            unread: true,
            is_noise: false,
            is_triaged: false,
            is_own: false,
            filter_matched: true,
        });
        let d1 = tr.observe("mail", "Team mail", "unread", true, false, &batch1, t0 + 10_000);
        assert!(d1.emit_toast);
        assert_eq!(d1.toast_title, "Release sign-off");
        assert_eq!(d1.toast_body, "Ada Lovelace");

        // NT-05: second batch within 5 min -> suppressed; flush after 5 min -> coalesced
        let mut batch2 = batch1.clone();
        batch2.push(NotifyCandidate {
            id: "m-2".into(),
            title: "Build green".into(),
            sender: "CI".into(),
            unread: true,
            is_noise: false,
            is_triaged: false,
            is_own: false,
            filter_matched: true,
        });
        let d2 = tr.observe("mail", "Team mail", "unread", true, false, &batch2, t0 + 60_000);
        assert!(!d2.emit_toast);
        assert_eq!(d2.attention_count, 2);

        let fl = tr.flush_coalesced("mail", "Team mail", true, false, t0 + 320_000).unwrap();
        assert_eq!(fl.0, "2 new items in Team mail");
        assert_eq!(fl.1, "Latest: Build green");

        // Opening clears unseen so no further toast fires
        tr.mark_opened("mail");
        assert!(tr.flush_coalesced("mail", "Team mail", true, false, t0 + 700_000).is_none());

        // NT-03 & NT-04: 3 new items while app in front -> no toast, Attention row shows "Team mail · 3 new items"
        let mut batch3 = batch2.clone();
        for n in 3..=5 {
            batch3.push(NotifyCandidate {
                id: format!("m-{n}"),
                title: format!("Item {n}"),
                sender: "Sam".into(),
                unread: true,
                is_noise: false,
                is_triaged: false,
                is_own: false,
                filter_matched: true,
            });
        }
        // NT-06: noise/triaged/own/unmatched ignored
        batch3.push(NotifyCandidate {
            id: "m-noise".into(),
            title: "Automatic reply".into(),
            sender: "Bot".into(),
            unread: true,
            is_noise: true,
            is_triaged: false,
            is_own: false,
            filter_matched: true,
        });
        let d3 = tr.observe("mail", "Team mail", "unread", true, true, &batch3, t0 + 800_000);
        assert!(!d3.emit_toast);
        assert_eq!(d3.attention_count, 3);
        assert_eq!(d3.attention_label, "Team mail · 3 new items");
    }
}
