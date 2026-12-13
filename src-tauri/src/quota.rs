//! Context usage telemetry, prompt-cache math, and `agy usage` quota reader (`03 §4.9`, `CTX-01..05`, `CRD-01`).

use crate::engine::agy::AgyBackend;
use crate::engine::{EngineBackend, UsageBucket};
use crate::sessions;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const QUOTA_CACHE_TTL: Duration = Duration::from_secs(300);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeToolEntry {
    pub tool: String,
    pub size: usize,
    pub turn: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionContextInfo {
    pub id: String,
    pub tokens: u64,
    pub limit: u64,
    pub pct: u8,
    pub level: String, // green | amber | red
    pub model: String,
    pub tier: String,
    pub measured: bool,
    pub cache_read_tokens: u64,
    pub cache_expires_at: u64,
    pub cache_ttl_sec: u64,
    pub cold_rewrites: u32,
    pub total_requests: u32,
    pub largest_tools: Vec<LargeToolEntry>,
}

/// Lookup model context window size (`03 §4.9`, `CTX-05`).
pub fn lookup_window(model: &str, tier: &str, custom_policy: Option<&Value>) -> (u64, bool) {
    let low = model.to_ascii_lowercase();
    let t = if tier.is_empty() { "long_context" } else { tier };

    // 1. User overrides in `context_policy.windows[model][tier]`
    if let Some(wins) = custom_policy.and_then(|p| p.get("windows")).and_then(|v| v.as_object()) {
        if let Some(v) = wins
            .get(&low)
            .and_then(|m| m.get(t))
            .and_then(|n| n.as_u64())
        {
            return (v.max(10_000), true);
        }
        if let Some(v) = wins
            .get("*")
            .and_then(|m| m.get(t))
            .and_then(|n| n.as_u64())
        {
            return (v.max(10_000), false);
        }
    }

    // 2. Built-in measured defaults (Antigravity Gemini 4 & Claude 5.5 + spec table)
    if low.starts_with("gemini-4") || low.starts_with("gemini-pro-orchestrator") {
        return (1_048_576, true);
    }
    if low.starts_with("claude-opus-5.5") || low.starts_with("claude-opus-5-5") || low.starts_with("claude-sonnet-5") {
        return (if t == "default" { 200_000 } else { 1_000_000 }, true);
    }
    if low.starts_with("claude-opus-4.8") {
        return (936_000, true);
    }
    if low.starts_with("gpt-5.6") {
        return (922_000, true);
    }
    if low.starts_with("gemini-3.8-flash") {
        return (200_000, true);
    }

    if t == "default" {
        (200_000, false)
    } else {
        (1_000_000, false)
    }
}

pub fn context_level(tokens: u64, limit: u64) -> (u8, &'static str) {
    if limit == 0 {
        return (0, "green");
    }
    let ratio = (tokens as f64) / (limit as f64);
    let pct = (ratio * 100.0).round().clamp(0.0, 100.0) as u8;
    let lvl = if ratio >= 0.85 {
        "red"
    } else if ratio >= 0.60 {
        "amber"
    } else {
        "green"
    };
    (pct, lvl)
}

/// Inspect a session's Antigravity `transcript.jsonl` to compute context usage, cache TTL, and top-5 tool results (`CTX-01..05`).
pub fn compute_session_context(
    sid: &str,
    conv_id_override: Option<&str>,
    model_hint: Option<&str>,
    custom_policy: Option<&Value>,
) -> SessionContextInfo {
    let target_id = conv_id_override.filter(|s| !s.is_empty()).unwrap_or(sid);
    let path = sessions::transcript_path(target_id);
    let mut last_tokens: u64 = 0;
    let mut last_cache_read: u64 = 0;
    let mut last_model = model_hint.unwrap_or("").to_string();
    let mut cold_rewrites: u32 = 0;
    let mut total_requests: u32 = 0;
    let mut tool_sizes: Vec<LargeToolEntry> = Vec::new();
    let mut turn_idx: usize = 0;

    if let Ok(raw) = fs::read_to_string(&path) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            let typ = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
            if typ == "USER_INPUT" {
                turn_idx += 1;
            } else if typ == "PLANNER_RESPONSE" {
                total_requests += 1;
                if let Some(m) = v.get("model").and_then(|x| x.as_str()) {
                    if !m.is_empty() {
                        last_model = m.to_string();
                    }
                }
                let in_tok = v.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
                let out_tok = v.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
                let cache_rd = v
                    .get("cache_read_tokens")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0);
                let cur = in_tok + out_tok;
                if cur > 0 {
                    last_tokens = cur;
                    last_cache_read = cache_rd;
                    if total_requests > 1 && in_tok > 0 && cache_rd < in_tok / 2 {
                        cold_rewrites += 1;
                    }
                }
            } else if typ == "GENERIC" {
                if let Some(content) = v.get("content").and_then(|x| x.as_str()) {
                    let sz = content.len();
                    if sz >= 512 {
                        let tool = v
                            .get("tool_name")
                            .or_else(|| v.get("name"))
                            .and_then(|x| x.as_str())
                            .unwrap_or("tool_result")
                            .to_string();
                        tool_sizes.push(LargeToolEntry {
                            tool,
                            size: sz,
                            turn: turn_idx.max(1),
                        });
                    }
                }
            }
        }
    }

    tool_sizes.sort_by(|a, b| b.size.cmp(&a.size));
    tool_sizes.truncate(5);

    let (limit, measured) = lookup_window(&last_model, "long_context", custom_policy);
    let (pct, lvl) = context_level(last_tokens, limit);

    let cache_ttl_sec: u64 = if last_model.to_ascii_lowercase().contains("gpt") {
        1800
    } else {
        300
    };
    let last_mtime = sessions::transcript_mtime_ms(target_id).unwrap_or(0);
    let cache_expires_at = if last_mtime > 0 && total_requests > 0 {
        last_mtime + cache_ttl_sec * 1000
    } else {
        0
    };

    SessionContextInfo {
        id: sid.to_string(),
        tokens: last_tokens,
        limit,
        pct,
        level: lvl.to_string(),
        model: if last_model.is_empty() {
            "auto".to_string()
        } else {
            last_model
        },
        tier: "long_context".to_string(),
        measured,
        cache_read_tokens: last_cache_read,
        cache_expires_at,
        cache_ttl_sec,
        cold_rewrites,
        total_requests,
        largest_tools: tool_sizes,
    }
}

struct CachedQuota {
    fetched: Instant,
    payload: Value,
}

static QUOTA_CACHE: OnceLock<Mutex<HashMap<String, CachedQuota>>> = OnceLock::new();

/// Clear cached `agy usage` quota (e.g. after switching accounts or signing out).
pub fn invalidate_quota_cache(agy_path: Option<&str>) {
    if let Some(cache) = QUOTA_CACHE.get() {
        if let Ok(mut g) = cache.lock() {
            if let Some(p) = agy_path {
                g.remove(p);
            } else {
                g.clear();
            }
        }
    }
}

/// Fetch live quota via `agy usage`, cached for 5 minutes (`CRD-01`, `03 §4.9`).
pub fn fetch_agy_quota(agy_path: &str, force_refresh: bool) -> Value {
    let cache = QUOTA_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if !force_refresh {
        if let Ok(g) = cache.lock() {
            if let Some(entry) = g.get(agy_path) {
                if entry.fetched.elapsed() < QUOTA_CACHE_TTL {
                    return entry.payload.clone();
                }
            }
        }
    }

    let backend = AgyBackend::new();
    let payload = match backend.read_usage(agy_path) {
        Ok(entries) => format_quota_payload(&entries),
        Err(why) => json!({
            "available": false,
            "error": why,
            "summary": Value::Null,
            "minPercentRemaining": 100,
            "entries": [],
            "fetchedAt": now_ms()
        }),
    };

    if let Ok(mut g) = cache.lock() {
        g.insert(
            agy_path.to_string(),
            CachedQuota {
                fetched: Instant::now(),
                payload: payload.clone(),
            },
        );
    }
    payload
}

pub fn format_quota_payload(entries: &[UsageBucket]) -> Value {
    let mut min_pct: u8 = 100;
    // Deduplicate by short model family, keeping the lowest remaining % for each family in first-seen order
    let mut fam_order: Vec<String> = Vec::new();
    let mut fam_min: HashMap<String, u8> = HashMap::new();
    for e in entries {
        if e.remaining_pct < min_pct {
            min_pct = e.remaining_pct;
        }
        let short_fam = e
            .family
            .split_whitespace()
            .next()
            .unwrap_or(&e.family)
            .to_string();
        if let Some(prev) = fam_min.get_mut(&short_fam) {
            if e.remaining_pct < *prev {
                *prev = e.remaining_pct;
            }
        } else {
            fam_order.push(short_fam.clone());
            fam_min.insert(short_fam, e.remaining_pct);
        }
    }
    let summary_parts: Vec<String> = fam_order
        .into_iter()
        .take(3)
        .filter_map(|fam| fam_min.get(&fam).map(|pct| format!("{fam} {pct}%")))
        .collect();
    let summary = if summary_parts.is_empty() {
        "Quota: ready".to_string()
    } else {
        format!("Quota: {}", summary_parts.join(" · "))
    };
    json!({
        "available": !entries.is_empty(),
        "summary": summary,
        "minPercentRemaining": min_pct,
        "low": min_pct < 10,
        "entries": entries,
        "fetchedAt": now_ms()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctx_01_05_window_lookup_and_levels() {
        assert_eq!(lookup_window("gemini-4-neon-high", "long_context", None), (1_048_576, true));
        assert_eq!(lookup_window("claude-opus-5-5", "long_context", None), (1_000_000, true));
        assert_eq!(lookup_window("unknown-model", "default", None), (200_000, false));
        assert_eq!(context_level(100_000, 1_000_000), (10, "green"));
        assert_eq!(context_level(650_000, 1_000_000), (65, "amber"));
        assert_eq!(context_level(860_000, 1_000_000), (86, "red"));
    }

    #[test]
    fn crd_01_formats_agy_quota_and_flags_low_under_10_pct() {
        let entries = vec![
            UsageBucket {
                family: "Gemini Models".into(),
                window: "Weekly Limit Remaining".into(),
                remaining_pct: 100,
                resets_at: Some("2026-12-20T03:49:06Z".into()),
            },
            UsageBucket {
                family: "Gemini Models".into(),
                window: "Five Hour Limit Remaining".into(),
                remaining_pct: 95,
                resets_at: Some("2026-12-09T09:00:00Z".into()),
            },
            UsageBucket {
                family: "Claude and GPT models".into(),
                window: "Weekly Limit Remaining".into(),
                remaining_pct: 8,
                resets_at: None,
            },
        ];
        let v = format_quota_payload(&entries);
        assert_eq!(v["available"], true);
        assert_eq!(v["low"], true);
        assert_eq!(v["minPercentRemaining"], 8);
        let summary = v["summary"].as_str().unwrap();
        assert_eq!(summary, "Quota: Gemini 95% · Claude 8%");
    }
}
