use crate::config::atomic_write_json;
use crate::engine::{EngineBackend, ModelInfo};
use crate::workspace::now_epoch_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelsCache {
    pub models: Vec<ModelEntry>,
    pub efforts: Vec<String>,
    pub at: u64,
    pub source: String,
}

pub fn price_tag_for_model(id: &str) -> &'static str {
    let low = id.to_ascii_lowercase();
    if low.contains("opus") || low.contains("xhigh") || low.contains("neon-high") {
        "hi"
    } else if low.contains("hydrogen-low") || low.contains("flash") || low.contains("-low") {
        "low"
    } else if low.contains("auto") || low.is_empty() {
        ""
    } else {
        "mid"
    }
}

/// Arrange discovered models per ENG-15: Auto first, then top representative of each family
/// (Gemini Neon, Opus, Sonnet, Gemini Hydrogen), then all others under "more".
pub fn arrange_models(discovered: &[ModelInfo]) -> Vec<ModelEntry> {
    let mut out = vec![ModelEntry {
        id: "auto".to_string(),
        label: "Auto (default)".to_string(),
        group: "top".to_string(),
        price: "".to_string(),
    }];

    let families: &[(&str, fn(&str) -> bool)] = &[
        ("neon", |id| id.contains("neon") && !id.contains("orchestrator")),
        ("opus", |id| id.contains("opus")),
        ("sonnet", |id| id.contains("sonnet")),
        ("hydrogen", |id| id.contains("hydrogen")),
        ("gpt", |id| id.contains("gpt") && !id.contains("codex")),
    ];

    let mut promoted = std::collections::HashSet::new();
    for (_, matcher) in families {
        if let Some(m) = discovered.iter().find(|m| {
            let low = m.id.to_ascii_lowercase();
            matcher(&low)
        }) {
            promoted.insert(m.id.clone());
            out.push(ModelEntry {
                id: m.id.clone(),
                label: m.label.clone(),
                group: "top".to_string(),
                price: price_tag_for_model(&m.id).to_string(),
            });
        }
    }

    for m in discovered {
        if promoted.contains(&m.id) || m.id.eq_ignore_ascii_case("auto") {
            continue;
        }
        out.push(ModelEntry {
            id: m.id.clone(),
            label: m.label.clone(),
            group: "more".to_string(),
            price: price_tag_for_model(&m.id).to_string(),
        });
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

pub fn refresh_models(
    sh_home: &Path,
    engine: &dyn EngineBackend,
    configured_path: &str,
) -> Result<ModelsCache, String> {
    let raw = engine.list_models(configured_path)?;
    let arranged = arrange_models(&raw);
    let cache = ModelsCache {
        models: arranged,
        efforts: EFFORTS.iter().map(|s| s.to_string()).collect(),
        at: now_epoch_ms(),
        source: "agy".to_string(),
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

    if !force {
        if let Some(cached) = load_models_cache(sh_home) {
            let age = now_epoch_ms().saturating_sub(cached.at);
            if !discovery_on || age < REFRESH_AGE_MS {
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
        }],
        efforts: EFFORTS.iter().map(|s| s.to_string()).collect(),
        at: now_epoch_ms(),
        source: "config".to_string(),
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

/// ENG-16: Effective model resolution (empty + new -> "auto"; vanished model -> "auto" + fallback notice).
pub fn effective_model(
    requested: Option<&str>,
    is_new: bool,
    cache: &ModelsCache,
) -> (Option<String>, bool) {
    let trimmed = requested.unwrap_or("").trim();
    if trimmed.is_empty() {
        return if is_new {
            (Some("auto".to_string()), false)
        } else {
            (None, false)
        };
    }
    if trimmed.eq_ignore_ascii_case("auto") {
        return (Some("auto".to_string()), false);
    }
    if cache.source == "agy" && !cache.models.iter().any(|m| m.id == trimmed) {
        return (Some("auto".to_string()), true);
    }
    (Some(trimmed.to_string()), false)
}

pub fn models_to_json(cache: &ModelsCache) -> Value {
    json!({
        "models": cache.models,
        "efforts": cache.efforts,
        "at": cache.at,
        "source": cache.source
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
        ];
        let arranged = arrange_models(&sample);
        assert_eq!(arranged[0].id, "auto");
        assert_eq!(arranged[0].group, "top");
        assert!(arranged.iter().any(|m| m.id == "gemini-4-neon-high" && m.group == "top"));
        assert!(arranged.iter().any(|m| m.id == "gemini-4-neon-low" && m.group == "more"));

        let cache = ModelsCache {
            models: arranged,
            efforts: EFFORTS.iter().map(|s| s.to_string()).collect(),
            at: 1,
            source: "agy".into(),
        };
        assert_eq!(effective_model(None, true, &cache), (Some("auto".into()), false));
        assert_eq!(effective_model(Some("vanished-model"), false, &cache), (Some("auto".into()), true));
        assert_eq!(effective_model(Some("gemini-4-neon-high"), false, &cache), (Some("gemini-4-neon-high".into()), false));

        assert!(is_valid_agent_name("research_agent-1.0"));
        assert!(!is_valid_agent_name("-bad"));
        assert!(!is_valid_agent_name(".hidden"));
        assert!(!is_valid_agent_name("has space"));
    }
}
