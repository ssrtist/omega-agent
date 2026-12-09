use crate::config::agy_home;
use crate::engine::{EngineBackend, EngineResolveInfo, ModelInfo, UsageBucket};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const MIN_AGY_VERSION: (u32, u32, u32) = (1, 5, 0);

pub struct AgyBackend;

impl AgyBackend {
    pub fn new() -> Self {
        Self
    }

    pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
        let token = raw
            .split_whitespace()
            .find(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
        let cleaned = token.trim_end_matches(|c: char| !c.is_ascii_digit());
        let mut parts = cleaned.split('.');
        let maj = parts.next()?.parse::<u32>().ok()?;
        let min = parts.next()?.parse::<u32>().ok()?;
        let pat = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        Some((maj, min, pat))
    }

    pub fn parse_models_output(stdout: &str) -> Vec<ModelInfo> {
        let mut out = Vec::new();
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((id, label)) = trimmed.split_once('\t') {
                let id = id.trim();
                let label = label.trim();
                if !id.is_empty() {
                    out.push(ModelInfo {
                        id: id.to_string(),
                        label: if label.is_empty() {
                            id.to_string()
                        } else {
                            label.to_string()
                        },
                    });
                }
            }
        }
        out
    }

    pub fn parse_usage_output(stdout: &str) -> Vec<UsageBucket> {
        let mut out = Vec::new();
        for line in stdout.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 3 {
                let pct = cols[2]
                    .trim()
                    .trim_end_matches('%')
                    .parse::<u8>()
                    .unwrap_or(0);
                let resets = cols
                    .get(3)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                out.push(UsageBucket {
                    family: cols[0].trim().to_string(),
                    window: cols[1].trim().to_string(),
                    remaining_pct: pct,
                    resets_at: resets,
                });
            }
        }
        out
    }

    fn find_on_path(bin: &str) -> Option<PathBuf> {
        let path_var = std::env::var_os("PATH")?;
        let candidates: Vec<String> = if bin.to_lowercase().ends_with(".exe") {
            vec![bin.to_string()]
        } else {
            vec![format!("{bin}.exe"), bin.to_string()]
        };
        for dir in std::env::split_paths(&path_var) {
            for c in &candidates {
                let full = dir.join(c);
                if full.is_file() {
                    return Some(full);
                }
            }
        }
        None
    }

    fn run_quiet(exe: &Path, args: &[&str]) -> Result<String, String> {
        let mut cmd = Command::new(exe);
        cmd.args(args);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd
            .output()
            .map_err(|e| format!("failed to run {}: {e}", exe.display()))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("exited with {}", out.status)
            } else {
                err
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
}

impl Default for AgyBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineBackend for AgyBackend {
    fn id(&self) -> &'static str {
        "agy"
    }

    fn display_name(&self) -> &'static str {
        "Antigravity CLI"
    }

    fn binary_name(&self) -> &'static str {
        "agy.exe"
    }

    fn home_dir(&self) -> PathBuf {
        agy_home()
    }

    fn resolve(&self, configured_path: &str) -> EngineResolveInfo {
        let trimmed = configured_path.trim();
        let (exe, source) = if !trimmed.is_empty() && trimmed != "agy" && trimmed != "agy.exe" {
            (Some(PathBuf::from(trimmed)), "config".to_string())
        } else {
            (Self::find_on_path("agy"), "path".to_string())
        };

        let min_str = format!(
            "{}.{}.{}",
            MIN_AGY_VERSION.0, MIN_AGY_VERSION.1, MIN_AGY_VERSION.2
        );

        let Some(exe_path) = exe.filter(|p| p.is_file()) else {
            return EngineResolveInfo {
                name: self.display_name().to_string(),
                path: trimmed.to_string(),
                source,
                found: false,
                version: None,
                version_ok: false,
                min_version: min_str,
                error: Some("agy.exe not found on PATH".to_string()),
            };
        };

        match Self::run_quiet(&exe_path, &["--version"]) {
            Ok(out) => {
                let ver_text = out.trim().to_string();
                let parsed = Self::parse_semver(&ver_text);
                let version_ok = parsed.is_some_and(|v| v >= MIN_AGY_VERSION);
                EngineResolveInfo {
                    name: self.display_name().to_string(),
                    path: exe_path.to_string_lossy().to_string(),
                    source,
                    found: true,
                    version: Some(ver_text),
                    version_ok,
                    min_version: min_str,
                    error: if version_ok {
                        None
                    } else {
                        Some("Antigravity CLI version is below minimum required".to_string())
                    },
                }
            }
            Err(e) => EngineResolveInfo {
                name: self.display_name().to_string(),
                path: exe_path.to_string_lossy().to_string(),
                source,
                found: true,
                version: None,
                version_ok: false,
                min_version: min_str,
                error: Some(e),
            },
        }
    }

    fn list_models(&self, configured_path: &str) -> Result<Vec<ModelInfo>, String> {
        let info = self.resolve(configured_path);
        if !info.found {
            return Err(info.error.unwrap_or_else(|| "agy.exe not found".into()));
        }
        let out = Self::run_quiet(Path::new(&info.path), &["models"])?;
        Ok(Self::parse_models_output(&out))
    }

    fn read_usage(&self, configured_path: &str) -> Result<Vec<UsageBucket>, String> {
        let info = self.resolve(configured_path);
        if !info.found {
            return Err(info.error.unwrap_or_else(|| "agy.exe not found".into()));
        }
        let out = Self::run_quiet(Path::new(&info.path), &["usage"])?;
        Ok(Self::parse_usage_output(&out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prd_05_parses_agy_semver_models_and_usage() {
        assert_eq!(AgyBackend::parse_semver("1.5.27\n"), Some((1, 5, 27)));
        assert!(AgyBackend::parse_semver("1.5.27").unwrap() >= MIN_AGY_VERSION);
        assert!(AgyBackend::parse_semver("1.4.9").unwrap() < MIN_AGY_VERSION);

        let models = AgyBackend::parse_models_output(
            "gemini-4-neon-high\tGemini 4 Neon (High)\nclaude-opus-5-5-high\tClaude Opus 5.5 (High)\n",
        );
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gemini-4-neon-high");
        assert_eq!(models[1].label, "Claude Opus 5.5 (High)");

        let usage = AgyBackend::parse_usage_output(
            "Gemini Models\tWeekly Limit Remaining\t29%\t2026-12-13T03:49:06Z\nGemini Models\tFive Hour Limit Remaining\t80%\t\n",
        );
        assert_eq!(usage.len(), 2);
        assert_eq!(usage[0].remaining_pct, 29);
        assert_eq!(usage[0].resets_at.as_deref(), Some("2026-12-13T03:49:06Z"));
        assert_eq!(usage[1].remaining_pct, 80);
        assert_eq!(usage[1].resets_at, None);
    }
}
