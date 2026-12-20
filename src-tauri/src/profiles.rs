//! Profiles export/import with diff preview (`PRF-01..05`, `HOOK-GEN-09`, `CT-27`),
//! instruction token expansion (`INS-01..08`, `CT-34`), and built-in `agy` engine rule builder (`RUL-01..04`).

use crate::config::{load_global_at, save_global_at};
use crate::connectors::{validate_def, WorkTypeDef};
use crate::secrets;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

pub const PROFILE_FORMAT: &str = "omega-profile";
pub const PROFILE_VERSION: u32 = 1;
pub const MAX_PROFILE_BYTES: usize = 1024 * 1024;
pub const MAX_PROFILE_WORK_TYPES: usize = 50;

pub const DEFAULT_STARTUP_PROMPT: &str =
    "Look at {kind} {item}: {title} and tell me what it needs from me.";

/// Built-in engine rules injected via `agy acp` `_meta.antigravity.systemPrompt.append` (`RUL-01..04`).
pub const RULE_ASK_BRIDGE: &str =
    "When you need clarification or want to ask a multiple-choice question, run `omega-ask \"<short question>\" --desc \"<plain description>\" --choices \"<choice 1>\" \"<choice 2>\" --recommend 1` so Omega Agent shows a cleanly formatted interactive Question Card (Question, plain description, then choices with recommendation) instead of printing plain-text numbered lists or stopping mid-task.";
pub const RULE_ASK_READONLY: &str =
    "In Read-only sessions, end your reply with a fenced ```harness-question``` JSON block when you need the user to pick an option.";
pub const RULE_ASK_UNATTENDED: &str =
    "If no answer arrives before timeout, proceed conservatively with the safest non-destructive option and explain the assumption.";
pub const RULE_NETWORK_RECOVERY: &str =
    "If a transient network error occurs, retry once with backoff and summarize what succeeded before failing.";
pub const RULE_ITEM_CITATIONS: &str =
    "Cite work items as `[<title>](item:<type>/<id>)` so Omega Agent can open them.";
pub const RULE_PARALLEL_TOOLS: &str =
    "When gathering independent context (reading multiple files, running independent searches or read-only checks), issue all independent tool calls in parallel in a single turn rather than sequentially.";

/// Compose the full `_meta.antigravity.systemPrompt.append` text cleanly without touching user git repos (`RUL-01..04`, `INS-01..04`).
pub fn build_engine_system_prompt_append(
    engine_rule_enabled: bool,
    network_recovery: bool,
    parallel_tools: bool,
    ask_mode: &str,
    policy: &str,
    has_bound_item_snapshot: bool,
    standing_instructions: &str,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if engine_rule_enabled {
        parts.push(RULE_ITEM_CITATIONS.to_string());
        if has_bound_item_snapshot {
            parts.push("The work item is described in item.json in this folder.".to_string());
        }
        if ask_mode != "off" {
            if policy == "read-only" {
                parts.push(RULE_ASK_READONLY.to_string());
            } else {
                parts.push(RULE_ASK_BRIDGE.to_string());
            }
            parts.push(RULE_ASK_UNATTENDED.to_string());
        }
        if network_recovery {
            parts.push(RULE_NETWORK_RECOVERY.to_string());
        }
    }
    if parallel_tools {
        parts.push(RULE_PARALLEL_TOOLS.to_string());
    }
    let st = standing_instructions.trim();
    if !st.is_empty() {
        parts.push(st.to_string());
    }
    parts.join("\n\n")
}

/// Expand instruction tokens (`04 §7.8`, `CT-34`) and report any unknown/unavailable tokens.
pub fn expand_instruction_tokens(
    template: &str,
    ctx: &HashMap<String, String>,
) -> (String, Vec<String>) {
    let mut out = String::with_capacity(template.len());
    let mut missing: Vec<String> = Vec::new();
    let mut seen_missing: HashSet<String> = HashSet::new();
    let bytes = template.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'{' {
            if let Some(rel_end) = template[i + 1..].find('}') {
                let tok = &template[i + 1..i + 1 + rel_end];
                if !tok.is_empty()
                    && tok
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                {
                    if let Some(val) = ctx.get(tok).filter(|v| !v.is_empty()) {
                        out.push_str(val);
                    } else if seen_missing.insert(tok.to_string()) {
                        missing.push(format!("{{{tok}}}"));
                    }
                    i = i + 1 + rel_end + 1;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    (out, missing)
}

/// Build an exportable Profile JSON object (`03 §8.8`, `PRF-01`, `04 §7.13`) — NEVER includes `trust` or secret values.
pub fn export_profile(sh_home: &Path, name: &str, only_type_id: Option<&str>) -> Value {
    let g = load_global_at(sh_home);
    let raw_wts: Vec<WorkTypeDef> = g
        .get("workTypes")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    let clean_wts: Vec<Value> = raw_wts
        .into_iter()
        .filter(|w| only_type_id.map(|id| w.id == id).unwrap_or(true))
        .map(|mut w| {
            w.trust = None; // Strip trust on export (04 §7.13)
            serde_json::to_value(w).unwrap_or_else(|_| json!({}))
        })
        .collect();

    let instructions = g.get("instructions").cloned().unwrap_or_else(|| {
        json!({
            "global": { "standing": "", "startup": "" },
            "categories": {}
        })
    });
    let triage_labels = g.get("triageLabels").cloned().unwrap_or_else(|| {
        json!({
            "done": "Done",
            "not-mine": "Not mine",
            "no-action": "No action needed",
            "ignore": "Ignore",
            "clear": "Clear"
        })
    });
    let default_filters = g.get("filterDefaults").cloned().unwrap_or_else(|| json!({}));
    let report_issue_url = g
        .get("profileExtras")
        .and_then(|e| e.get("reportIssueUrl"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    json!({
        "format": PROFILE_FORMAT,
        "version": PROFILE_VERSION,
        "name": if name.trim().is_empty() { "Omega Agent Profile" } else { name.trim() },
        "exportedFrom": format!("Omega Agent {}", env!("CARGO_PKG_VERSION")),
        "instructions": instructions,
        "triageLabels": triage_labels,
        "workTypes": clean_wts,
        "defaultFilters": default_filters,
        "reportIssueUrl": report_issue_url
    })
}

/// Save exported profile JSON to an absolute `.json` path, refusing > 1 MB or anything containing a stored secret (`03 §8.8`).
pub fn save_profile_file(sh_home: &Path, path_str: &str, text: &str) -> Result<Value, String> {
    if text.len() > MAX_PROFILE_BYTES {
        return Err("Profile exceeds 1 MB limit.".into());
    }
    let p = Path::new(path_str);
    if !p.is_absolute() || !path_str.to_ascii_lowercase().ends_with(".json") {
        return Err("Profile path must be an absolute .json file.".into());
    }
    // Check that no stored secret value leaked into profile text
    let g = load_global_at(sh_home);
    let wts: Vec<WorkTypeDef> = g
        .get("workTypes")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    for wt in &wts {
        for s in &wt.secrets {
            if let Some(val) = secrets::read_secret(&wt.id, &s.name) {
                if val.len() >= 4 && text.contains(&val) {
                    return Err("Refused to save profile: text contains a secret value.".into());
                }
            }
        }
    }
    // Also reject common raw token prefixes
    for prefix in ["ghp_", "github_pat_", "AIzaSy", "sk-ant-", "xoxb-"] {
        if text.contains(prefix) {
            return Err("Refused to save profile: text appears to contain a credential.".into());
        }
    }
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create folder: {e}"))?;
    }
    fs::write(p, text).map_err(|e| format!("write profile: {e}"))?;
    Ok(json!({ "saved": true, "path": path_str, "bytes": text.len() }))
}

/// Validate a profile JSON string and compute a per-work-type diff against existing config (`PRF-02..04`, `CT-27`).
pub fn preview_profile_import(sh_home: &Path, raw_json: &str) -> Result<Value, String> {
    let doc: Value = serde_json::from_str(raw_json).map_err(|e| format!("Invalid profile JSON: {e}"))?;
    if doc.get("format").and_then(|v| v.as_str()) != Some(PROFILE_FORMAT) {
        return Err(format!("Unsupported profile format (expected '{PROFILE_FORMAT}')."));
    }
    let ver = doc.get("version").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    if ver == 0 || ver > PROFILE_VERSION {
        return Err(format!("This profile was made for a newer Omega Agent (version {ver})."));
    }

    let raw_wts = doc
        .get("workTypes")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if raw_wts.len() > MAX_PROFILE_WORK_TYPES {
        return Err(format!("Profile cannot contain more than {MAX_PROFILE_WORK_TYPES} work types."));
    }

    let mut errors: Vec<String> = Vec::new();
    let mut parsed_wts: Vec<WorkTypeDef> = Vec::new();
    for (idx, wv) in raw_wts.iter().enumerate() {
        match serde_json::from_value::<WorkTypeDef>(wv.clone()) {
            Ok(def) => {
                if let Err(e) = validate_def(&def) {
                    errors.push(format!("{}: {e}", def.id));
                } else {
                    parsed_wts.push(def);
                }
            }
            Err(e) => errors.push(format!("workTypes[{idx}]: {e}")),
        }
    }
    if !errors.is_empty() {
        return Err(format!("Profile validation failed: {}", errors.join("; ")));
    }

    let g = load_global_at(sh_home);
    let existing: Vec<WorkTypeDef> = g
        .get("workTypes")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let existing_map: HashMap<String, WorkTypeDef> =
        existing.into_iter().map(|w| (w.id.clone(), w)).collect();

    let mut wt_diffs: Vec<Value> = Vec::new();
    for wt in &parsed_wts {
        let program = wt
            .cli
            .as_ref()
            .map(|c| c.command.clone())
            .or_else(|| {
                wt.web
                    .as_ref()
                    .and_then(|w| w.get("url").or_else(|| w.get("baseUrl")))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            })
            .unwrap_or_default();

        let (status, changed_fields) = if let Some(old) = existing_map.get(&wt.id) {
            let mut diffs = Vec::new();
            if old.label != wt.label {
                diffs.push("label");
            }
            if old.source != wt.source {
                diffs.push("source");
            }
            if serde_json::to_string(&old.cli).ok() != serde_json::to_string(&wt.cli).ok() {
                diffs.push("cli (execution)");
            }
            if serde_json::to_string(&old.web).ok() != serde_json::to_string(&wt.web).ok() {
                diffs.push("web (execution)");
            }
            if serde_json::to_string(&old.verbs).ok() != serde_json::to_string(&wt.verbs).ok() {
                diffs.push("verbs (execution)");
            }
            if diffs.is_empty() {
                ("same", diffs)
            } else {
                ("changed", diffs)
            }
        } else {
            ("new", Vec::new())
        };

        wt_diffs.push(json!({
            "id": wt.id,
            "label": wt.label,
            "kind": wt.kind,
            "source": wt.source,
            "program": program,
            "status": status,
            "changedFields": changed_fields,
            "secretsCount": wt.secrets.len(),
            "arrivesDisabledNeedsReview": true
        }));
    }

    let inst_cats: Vec<String> = doc
        .get("instructions")
        .and_then(|i| i.get("categories"))
        .and_then(|c| c.as_object())
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();

    Ok(json!({
        "ok": true,
        "name": doc.get("name").and_then(|v| v.as_str()).unwrap_or("Profile"),
        "exportedFrom": doc.get("exportedFrom").and_then(|v| v.as_str()).unwrap_or(""),
        "workTypes": wt_diffs,
        "instructionCategories": inst_cats,
        "hasTriageLabels": doc.get("triageLabels").and_then(|v| v.as_object()).is_some(),
        "hasDefaultFilters": doc.get("defaultFilters").and_then(|v| v.as_object()).map(|m| !m.is_empty()).unwrap_or(false)
    }))
}

/// Apply a validated profile import (`CT-27`, `HOOK-GEN-09`, `PRF-03`):
/// EVERY imported or replaced work type arrives `enabled: false` and `trust: None` (Needs review).
pub fn apply_profile_import(
    sh_home: &Path,
    raw_json: &str,
    opts: &Value,
) -> Result<Value, String> {
    // Re-validate first (refusals change nothing)
    let _ = preview_profile_import(sh_home, raw_json)?;
    let doc: Value = serde_json::from_str(raw_json).map_err(|e| e.to_string())?;
    let mut g = load_global_at(sh_home);
    let mut existing: Vec<WorkTypeDef> = g
        .get("workTypes")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    // decisions: { "<id>": "import" | "replace" | "copy" | "keep" | "skip" }
    let decisions = opts.get("workTypeDecisions").and_then(|v| v.as_object());
    let apply_instructions = opts.get("applyInstructions").and_then(|v| v.as_bool()).unwrap_or(true);
    let apply_triage_labels = opts.get("applyTriageLabels").and_then(|v| v.as_bool()).unwrap_or(true);
    let apply_filters = opts.get("applyDefaultFilters").and_then(|v| v.as_bool()).unwrap_or(true);

    let incoming: Vec<WorkTypeDef> = doc
        .get("workTypes")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    let mut imported_ids: Vec<String> = Vec::new();
    for mut wt in incoming {
        let action = decisions
            .and_then(|m| m.get(&wt.id))
            .and_then(|v| v.as_str())
            .unwrap_or("import");
        if action == "keep" || action == "skip" {
            continue;
        }
        // CT-27 / HOOK-GEN-09: ALWAYS disabled + Needs review on import/replace/copy
        wt.enabled = false;
        wt.trust = None;

        if action == "copy" {
            let mut n = 2usize;
            let base = wt.id.clone();
            while existing.iter().any(|x| x.id == format!("{base}-{n}")) {
                n += 1;
            }
            wt.id = format!("{base}-{n}");
            wt.label = format!("{} ({n})", wt.label);
            imported_ids.push(wt.id.clone());
            existing.push(wt);
        } else if let Some(pos) = existing.iter().position(|x| x.id == wt.id) {
            if action == "replace" || action == "import" {
                imported_ids.push(wt.id.clone());
                existing[pos] = wt;
            }
        } else {
            imported_ids.push(wt.id.clone());
            existing.push(wt);
        }
    }

    if let Some(obj) = g.as_object_mut() {
        obj.insert("workTypes".into(), json!(existing));
        if apply_instructions {
            if let Some(inst) = doc.get("instructions") {
                obj.insert("instructions".into(), inst.clone());
            }
        }
        if apply_triage_labels {
            if let Some(tl) = doc.get("triageLabels").and_then(|v| v.as_object()) {
                let mut clean: Map<String, Value> = tl.clone();
                clean.entry("clear".to_string()).or_insert_with(|| json!("Clear"));
                obj.insert("triageLabels".into(), Value::Object(clean));
            }
        }
        if apply_filters {
            if let Some(df) = doc.get("defaultFilters") {
                obj.insert("filterDefaults".into(), df.clone());
            }
        }
        if let Some(url) = doc.get("reportIssueUrl").and_then(|v| v.as_str()) {
            let extras = obj
                .entry("profileExtras".to_string())
                .or_insert_with(|| json!({}));
            if let Some(eo) = extras.as_object_mut() {
                eo.insert("reportIssueUrl".into(), json!(url));
            }
        }
    }
    save_global_at(sh_home, &g)?;
    Ok(json!({ "ok": true, "importedIds": imported_ids }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::now_epoch_ms;

    #[test]
    fn ct_34_instruction_token_expansion_and_unknown_reporting() {
        let mut ctx = HashMap::new();
        ctx.insert("item".into(), "T-42".into());
        ctx.insert("title".into(), "Fix build".into());
        ctx.insert("field.owner".into(), "Ada".into());
        ctx.insert("link".into(), "[Fix build](item:tickets/T-42)".into());

        let (expanded, missing) = expand_instruction_tokens(
            "Check {link} owned by {field.owner} ({field.nonexistent}, {unknown})",
            &ctx,
        );
        assert_eq!(expanded, "Check [Fix build](item:tickets/T-42) owned by Ada (, )");
        assert_eq!(missing, vec!["{field.nonexistent}", "{unknown}"]);
    }

    #[test]
    fn ct_27_prf_01_to_05_profile_export_zero_secrets_and_disabled_needs_review_import() {
        std::env::set_var("SH_TEST_MEMORY_SECRETS", "1");
        let home = std::env::temp_dir().join(format!("sh-prof-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();

        let rt = crate::connectors::ConnectorRuntime::new(home.clone(), home.clone(), 4);
        let def: WorkTypeDef = serde_json::from_value(json!({
            "schemaVersion": 1,
            "id": "team-cli",
            "label": "Team CLI",
            "kind": "list",
            "source": "cli",
            "enabled": true,
            "cli": { "command": "python", "args": ["tool.py"] },
            "secrets": [{ "name": "MY_TOKEN", "label": "My Token", "required": true }]
        }))
        .unwrap();
        rt.save_def(def, true).unwrap();
        secrets::write_secret("team-cli", "MY_TOKEN", "TOP_SECRET_VALUE_99").unwrap();

        // Export strips trust and never includes secret values
        let exported = export_profile(&home, "Team Pack", None);
        let exp_text = serde_json::to_string_pretty(&exported).unwrap();
        assert!(!exp_text.contains("TOP_SECRET_VALUE_99"));
        assert!(exported["workTypes"][0]["trust"].is_null());

        // save_profile_file refuses text containing stored secret
        let bad_path = home.join("bad.json");
        assert!(save_profile_file(&home, &bad_path.to_string_lossy(), "secret=TOP_SECRET_VALUE_99").is_err());

        // Import into fresh home -> disabled + Needs review (CT-27)
        let home2 = std::env::temp_dir().join(format!("sh-prof2-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&home2);
        fs::create_dir_all(&home2).unwrap();

        let diff = preview_profile_import(&home2, &exp_text).unwrap();
        assert_eq!(diff["workTypes"][0]["status"], "new");
        assert_eq!(diff["workTypes"][0]["program"], "python");
        assert_eq!(diff["workTypes"][0]["arrivesDisabledNeedsReview"], true);

        let applied = apply_profile_import(&home2, &exp_text, &json!({})).unwrap();
        assert_eq!(applied["ok"], true);
        let rt2 = crate::connectors::ConnectorRuntime::new(home2.clone(), home2.clone(), 4);
        let imported = rt2.list_defs();
        assert_eq!(imported.len(), 1);
        assert!(!imported[0].enabled, "imported connector must start disabled");
        assert!(imported[0].trust.is_none(), "imported connector must start Needs review");

        // RUL-01..04 engine rule builder
        let prompt_append = build_engine_system_prompt_append(true, true, true, "on", "allow-all", true, "Always write tests.");
        assert!(prompt_append.contains("omega-ask"));
        assert!(prompt_append.contains("item.json"));
        assert!(prompt_append.contains("in parallel"));
        assert!(prompt_append.contains("Always write tests."));

        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&home2);
    }
}
