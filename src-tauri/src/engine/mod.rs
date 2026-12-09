pub mod agy;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineResolveInfo {
    pub name: String,
    pub path: String,
    pub source: String,
    pub found: bool,
    pub version: Option<String>,
    pub version_ok: bool,
    pub min_version: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageBucket {
    pub family: String,
    pub window: String,
    pub remaining_pct: u8,
    pub resets_at: Option<String>,
}

/// Pluggable CLI inference engine abstraction (Antigravity `agy.exe` is the primary backend).
pub trait EngineBackend: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn binary_name(&self) -> &'static str;
    fn home_dir(&self) -> PathBuf;
    fn resolve(&self, configured_path: &str) -> EngineResolveInfo;
    fn list_models(&self, configured_path: &str) -> Result<Vec<ModelInfo>, String>;
    fn read_usage(&self, configured_path: &str) -> Result<Vec<UsageBucket>, String>;
}
