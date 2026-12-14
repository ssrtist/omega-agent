use crate::accounts::load_accounts_store;
use crate::config::atomic_write_json;
use crate::engine::{EngineBackend, ModelInfo};
use crate::workspace::now_epoch_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const EFFORTS: &[&str] = &["none", "minimal", "low", "medium", "high", "xhigh", "max"];
pub const STARTUP_MIN_AGE_MS: u64 = 10 * 60 * 1000;
pub const REFRESH_AGE_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub label: String,
    pub group: String, // "top" | "more"
    pub price: String, // "hi" | "mid" | "low" | ""
    #[serde(default)]
    pub efforts: Vec<String>,
    #[serde(default, rename = "defaultEffort")]
    pub default_effort: String,
    #[serde(default)]
    pub variants: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelsCache {
    pub models: Vec<ModelEntry>,
    pub efforts: Vec<String>,
    pub at: u64,
    pub source: String,
    #[serde(default, rename = "accountId")]
    pub account_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTurnModel {
    pub cli_model: Option<String>,
    pub cli_effort: Option<String>,
    pub acp_model: String,
    pub effort: String,
    pub fell_back: bool,
}

pub fn split_model_effort_id(id: &str) -> (&str, Option<&str>) {
    let low = id.to_ascii_lowercase();
    for eff in ["xhigh", "minimal", "medium", "high", "low", "max", "none"] {
        let suffix = format!("-{eff}");
        if low.ends_with(&suffix) && id.len() > suffix.len() {
            let split_at = id.len() - suffix.len();
            return (&id[..split_at], Some(eff));
        }
    }
    (id, None)
}

pub fn strip_effort_label(label: &str) -> String {
    let trimmed = label.trim();
    for eff in ["(XHigh)", "(Minimal)", "(Medium)", "(High)", "(Low)", "(Max)", "(None)"] {
        if trimmed.len() > eff.len()
            && trimmed[trimmed.len() - eff.len()..].eq_ignore_ascii_case(eff)
        {
            return trimmed[..trimmed.len() - eff.len()].trim().to_string();
        }
    }
    trimmed.to_string()
}

pub fn price_tag_for_model(id: &str) -> &'static str {
    let low = id.to_ascii_lowercase();
    if low.contains("auto") || low.is_empty() {
        ""
    } else if low.contains("opus") || low.contains("xhigh") || low.contains("neon") {
        "hi"
    } else if low.contains("hydrogen") || low.contains("flash") || low.contains("-low") {
        "low"
    } else {
        "mid"
    }
}

fn sort_efforts(efforts: Vec<String>) -> Vec<String> {
    let mut out = efforts;
    out.sort_by_key(|e| {
        EFFORTS
            .iter()
            .position(|x| x.eq_ignore_ascii_case(e))
            .unwrap_or(99)
    });
    out.dedup();
    out
}

/// Arrange discovered models per ENG-15: Auto first, grouped by base family without duplicating
/// effort levels in the model label, top representative of each family first, then "more".
pub fn arrange_models(discovered: &[ModelInfo]) -> Vec<ModelEntry> {
    let mut out = vec![ModelEntry {
        id: "auto".to_string(),
        label: "Auto (default)".to_string(),
        group: "top".to_string(),
        price: "".to_string(),
        efforts: Vec::new(),
        default_effort: String::new(),
        variants: HashMap::new(),
    }];

    struct BaseAcc {
        id: String,
        label: String,
        efforts: Vec<String>,
        variants: HashMap<String, String>,
    }

    let mut order: Vec<String> = Vec::new();
    let mut by_base: HashMap<String, BaseAcc> = HashMap::new();

    for m in discovered {
        if m.id.eq_ignore_ascii_case("auto") {
            continue;
        }
        let (base_raw, eff_opt) = split_model_effort_id(&m.id);
        let base_id = base_raw.to_string();
        let base_label = if eff_opt.is_some() {
            strip_effort_label(&m.label)
        } else {
            m.label.trim().to_string()
        };

        let acc = by_base.entry(base_id.clone()).or_insert_with(|| {
            order.push(base_id.clone());
            BaseAcc {
                id: base_id,
                label: base_label,
                efforts: Vec::new(),
                variants: HashMap::new(),
            }
        });
        if let Some(eff) = eff_opt {
            if !acc.efforts.iter().any(|e| e == eff) {
                acc.efforts.push(eff.to_string());
            }
            acc.variants.insert(eff.to_string(), m.id.clone());
        }
    }

    let grouped: Vec<ModelEntry> = order
        .into_iter()
        .filter_map(|id| by_base.remove(&id))
        .map(|acc| {
            let efforts = sort_efforts(acc.efforts);
            let default_effort = if efforts.iter().any(|e| e == "high") {
                "high".to_string()
            } else if efforts.iter().any(|e| e == "medium") {
                "medium".to_string()
            } else {
                efforts.first().cloned().unwrap_or_default()
            };
            ModelEntry {
                price: price_tag_for_model(&acc.id).to_string(),
                id: acc.id,
                label: acc.label,
                group: "more".to_string(),
                efforts,
                default_effort,
                variants: acc.variants,
            }
        })
        .collect();

    let families: &[(&str, fn(&str) -> bool)] = &[
        ("neon", |id| id.contains("neon") && !id.contains("orchestrator")),
        ("opus", |id| id.contains("opus")),
        ("sonnet", |id| id.contains("sonnet")),
        ("hydrogen", |id| id.contains("hydrogen")),
        ("gpt", |id| id.contains("gpt") && !id.contains("codex")),
    ];

    let mut promoted = std::collections::HashSet::new();
    for (_, matcher) in families {
        if let Some(m) = grouped.iter().find(|m| {
            let low = m.id.to_ascii_lowercase();
            matcher(&low)
        }) {
            promoted.insert(m.id.clone());
            let mut top_entry = m.clone();
            top_entry.group = "top".to_string();
            out.push(top_entry);
        }
    }

    for m in grouped {
        if promoted.contains(&m.id) {
            continue;
        }
        out.push(m);
    }
    out
}

pub fn load_models_cache(sh_home: &Path) -> Option<ModelsCache> {
    let raw = fs::read_to_string(sh_home.join("models.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_models_cache(sh_home: &Path, cache: &ModelsCache) {
    if let Ok(v) = serde_json::to_value(cache) {
        let _ = atomic_write_json(&sh_home.join("models.json"), &v);
    }
}

fn cache_needs_upgrade(cache: &ModelsCache) -> bool {
    cache.models.iter().any(|m| {
        !m.id.eq_ignore_ascii_case("auto")
            && split_model_effort_id(&m.id).1.is_some()
            && m.variants.is_empty()
    })
}

pub fn refresh_models(
    sh_home: &Path,
    engine: &dyn EngineBackend,
    configured_path: &str,
) -> Result<ModelsCache, String> {
    let raw = engine.list_models(configured_path)?;
    let arranged = arrange_models(&raw);
    let account_id = load_accounts_store(sh_home).active_id;
    let cache = ModelsCache {
        models: arranged,
        efforts: EFFORTS.iter().map(|s| s.to_string()).collect(),
        at: now_epoch_ms(),
        source: "agy".to_string(),
        account_id,
    };
    save_models_cache(sh_home, &cache);
    Ok(cache)
}

pub fn get_or_refresh_models(
    sh_home: &Path,
    config: &Value,
    engine: &dyn EngineBackend,
    force: bool,
) -> ModelsCache {
    let discovery_on = config
        .get("modelDiscovery")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let configured_path = config
        .get("agyPath")
        .and_then(|v| v.as_str())
        .unwrap_or("agy");
    let current_account = load_accounts_store(sh_home).active_id;

    if !force {
        if let Some(cached) = load_models_cache(sh_home) {
            let age = now_epoch_ms().saturating_sub(cached.at);
            let same_account = cached.account_id == current_account;
            let legacy_cache = cache_needs_upgrade(&cached);
            if !discovery_on || (age < REFRESH_AGE_MS && same_account && !legacy_cache) {
                return cached;
            }
        }
    }

    if discovery_on {
        if let Ok(fresh) = refresh_models(sh_home, engine, configured_path) {
            return fresh;
        }
    }

    if let Some(cached) = load_models_cache(sh_home) {
        return cached;
    }

    ModelsCache {
        models: vec![ModelEntry {
            id: "auto".to_string(),
            label: "Auto (default)".to_string(),
            group: "top".to_string(),
            price: "".to_string(),
            efforts: Vec::new(),
            default_effort: String::new(),
            variants: HashMap::new(),
        }],
        efforts: EFFORTS.iter().map(|s| s.to_string()).collect(),
        at: now_epoch_ms(),
        source: "config".to_string(),
        account_id: current_account,
    }
}

/// ENG-17: Custom agent name validated `[A-Za-z0-9._-]{1,80}`, not starting with `-` or `.`.
pub fn is_valid_agent_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 80 {
        return false;
    }
    if name.starts_with('-') || name.starts_with('.') {
        return false;
    }
    name.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
}

/// Resolve requested `(model, effort)` into CLI (`--model` + optional `--effort`) and ACP (`model` + `thought_level`).
/// Supports both grouped base IDs (`gemini-4-neon`) and legacy suffixed IDs (`gemini-4-neon-low`).
pub fn resolve_model_for_turn(
    requested_model: Option<&str>,
    requested_effort: Option<&str>,
    is_new: bool,
    cache: &ModelsCache,
) -> ResolvedTurnModel {
    let trimmed = requested_model.unwrap_or("").trim();
    let req_eff = requested_effort.unwrap_or("").trim().to_ascii_lowercase();

    if trimmed.is_empty() {
        return ResolvedTurnModel {
            cli_model: if is_new { Some("auto".to_string()) } else { None },
            cli_effort: if req_eff.is_empty() { None } else { Some(req_eff.clone()) },
            acp_model: "auto".to_string(),
            effort: req_eff,
            fell_back: false,
        };
    }
    if trimmed.eq_ignore_ascii_case("auto") {
        return ResolvedTurnModel {
            cli_model: Some("auto".to_string()),
            cli_effort: if req_eff.is_empty() { None } else { Some(req_eff.clone()) },
            acp_model: "auto".to_string(),
            effort: req_eff,
            fell_back: false,
        };
    }

    let (base_part, implied_eff) = split_model_effort_id(trimmed);
    let eff = if !req_eff.is_empty() {
        req_eff
    } else {
        implied_eff.unwrap_or("").to_string()
    };

    if let Some(entry) = cache
        .models
        .iter()
        .find(|m| m.id == trimmed || m.id == base_part || m.variants.values().any(|v| v == trimmed))
    {
        let final_eff = if entry.efforts.is_empty() {
            String::new()
        } else {
            eff
        };
        let cli_id = if !final_eff.is_empty() {
            entry
                .variants
                .get(&final_eff)
                .cloned()
                .or_else(|| {
                    if !entry.default_effort.is_empty() {
                        entry.variants.get(&entry.default_effort).cloned()
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| entry.id.clone())
        } else if !entry.default_effort.is_empty() {
            entry
                .variants
                .get(&entry.default_effort)
                .cloned()
                .unwrap_or_else(|| entry.id.clone())
        } else {
            entry.id.clone()
        };
        let cli_effort = if !final_eff.is_empty() && !entry.variants.contains_key(&final_eff) {
            Some(final_eff.clone())
        } else {
            None
        };
        return ResolvedTurnModel {
            cli_model: Some(cli_id),
            cli_effort,
            acp_model: entry.id.clone(),
            effort: final_eff,
            fell_back: false,
        };
    }

    if cache.source == "agy" {
        return ResolvedTurnModel {
            cli_model: Some("auto".to_string()),
            cli_effort: if eff.is_empty() { None } else { Some(eff.clone()) },
            acp_model: "auto".to_string(),
            effort: eff,
            fell_back: true,
        };
    }

    ResolvedTurnModel {
        cli_model: Some(trimmed.to_string()),
        cli_effort: if eff.is_empty() { None } else { Some(eff.clone()) },
        acp_model: base_part.to_string(),
        effort: eff,
        fell_back: false,
    }
}

/// ENG-16: Effective model resolution (empty + new -> "auto"; vanished model -> "auto" + fallback notice).
pub fn effective_model(
    requested: Option<&str>,
    is_new: bool,
    cache: &ModelsCache,
) -> (Option<String>, bool) {
    let resolved = resolve_model_for_turn(requested, None, is_new, cache);
    (resolved.cli_model, resolved.fell_back)
}

pub fn models_to_json(cache: &ModelsCache) -> Value {
    json!({
        "models": cache.models,
        "efforts": cache.efforts,
        "at": cache.at,
        "source": cache.source,
        "accountId": cache.account_id
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eng_15_16_17_model_arrangement_fallback_and_agent_validation() {
        let sample = vec![
            ModelInfo { id: "gemini-4-neon-high".into(), label: "Gemini 4 Neon (High)".into() },
            ModelInfo { id: "gemini-4-neon-low".into(), label: "Gemini 4 Neon (Low)".into() },
            ModelInfo { id: "claude-opus-5-5-high".into(), label: "Claude Opus 5.5 (High)".into() },
            ModelInfo { id: "gemini-4-hydrogen-low".into(), label: "Gemini 4 Hydrogen (Low)".into() },
            ModelInfo { id: "gemini-pro-orchestrator-neon".into(), label: "Orchestrator (Neon)".into() },
        ];
        let arranged = arrange_models(&sample);
        assert_eq!(arranged[0].id, "auto");
        assert_eq!(arranged[0].group, "top");

        let neon = arranged.iter().find(|m| m.id == "gemini-4-neon").unwrap();
        assert_eq!(neon.label, "Gemini 4 Neon");
        assert_eq!(neon.group, "top");
        assert_eq!(neon.efforts, vec!["low".to_string(), "high".to_string()]);
        assert_eq!(neon.default_effort, "high");
        assert_eq!(neon.variants.get("low").map(String::as_str), Some("gemini-4-neon-low"));

        let orch = arranged.iter().find(|m| m.id == "gemini-pro-orchestrator-neon").unwrap();
        assert_eq!(orch.group, "more");
        assert!(orch.efforts.is_empty());

        let cache = ModelsCache {
            models: arranged,
            efforts: EFFORTS.iter().map(|s| s.to_string()).collect(),
            at: 1,
            source: "agy".into(),
            account_id: None,
        };
        assert_eq!(effective_model(None, true, &cache), (Some("auto".into()), false));
        assert_eq!(effective_model(Some("vanished-model"), false, &cache), (Some("auto".into()), true));
        assert_eq!(effective_model(Some("gemini-4-neon-low"), false, &cache), (Some("gemini-4-neon-low".into()), false));

        let res = resolve_model_for_turn(Some("gemini-4-neon"), Some("low"), false, &cache);
        assert_eq!(res.cli_model.as_deref(), Some("gemini-4-neon-low"));
        assert_eq!(res.acp_model, "gemini-4-neon");
        assert_eq!(res.effort, "low");
        assert!(!res.fell_back);

        assert!(is_valid_agent_name("research_agent-1.0"));
        assert!(!is_valid_agent_name("-bad"));
        assert!(!is_valid_agent_name(".hidden"));
        assert!(!is_valid_agent_name("has space"));
    }
}
