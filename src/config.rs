//! User configuration loading and management.

use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::osc::TitleTarget;

/// Global configuration settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Timeout for shell_command rules in milliseconds
    #[serde(default = "default_shell_timeout")]
    pub shell_timeout_ms: u64,

    /// Title when no rules match
    #[serde(default = "default_fallback_title")]
    pub fallback_title: String,

    /// Default targets when rule doesn't specify
    #[serde(default = "default_targets")]
    pub default_targets: Vec<String>,

    /// Rules to evaluate
    #[serde(default = "default_rules")]
    pub rules: Vec<RuleConfig>,
}

fn default_shell_timeout() -> u64 {
    500
}

fn default_fallback_title() -> String {
    "{dir}".to_string()
}

fn default_targets() -> Vec<String> {
    vec!["both".to_string()]
}

fn default_rules() -> Vec<RuleConfig> {
    vec![
        RuleConfig {
            rule_type: "package_json".to_string(),
            scope: Some("ancestors".to_string()),
            template: None,
            targets: None,
            name: Some("package.json".to_string()),
            field: None,
            include_branch: None,
            filename: None,
            use_content: None,
            command: None,
            timeout_ms: None,
            env_name: None,
        },
        RuleConfig {
            rule_type: "cargo_toml".to_string(),
            scope: Some("ancestors".to_string()),
            template: None,
            targets: None,
            name: Some("Cargo.toml".to_string()),
            field: None,
            include_branch: None,
            filename: None,
            use_content: None,
            command: None,
            timeout_ms: None,
            env_name: None,
        },
        RuleConfig {
            rule_type: "git_repo".to_string(),
            scope: None,
            template: Some("{repo}:{branch}".to_string()),
            targets: None,
            name: Some("git repo".to_string()),
            field: None,
            include_branch: Some(true),
            filename: None,
            use_content: None,
            command: None,
            timeout_ms: None,
            env_name: None,
        },
        RuleConfig {
            rule_type: "directory_name".to_string(),
            scope: Some("current".to_string()),
            template: None,
            targets: None,
            name: Some("directory".to_string()),
            field: None,
            include_branch: None,
            filename: None,
            use_content: None,
            command: None,
            timeout_ms: None,
            env_name: None,
        },
    ]
}

/// Configuration for a single rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleConfig {
    /// Rule type
    #[serde(rename = "type")]
    pub rule_type: String,

    /// Scope: "current" or "ancestors"
    pub scope: Option<String>,

    /// Template for formatting output
    pub template: Option<String>,

    /// Title targets
    pub targets: Option<Vec<String>>,

    /// Debug name for inspect command
    pub name: Option<String>,

    /// Field to extract (for package_json, cargo_toml)
    pub field: Option<String>,

    /// Include branch name (for git_repo)
    pub include_branch: Option<bool>,

    /// Filename to check (for file_exists)
    pub filename: Option<String>,

    /// Use file content as title (for file_exists)
    pub use_content: Option<bool>,

    /// Shell command to run (for shell_command)
    pub command: Option<String>,

    /// Timeout override for shell_command
    pub timeout_ms: Option<u64>,

    /// Environment variable name (for env_var)
    #[serde(rename = "env_name")]
    pub env_name: Option<String>,
}

impl Config {
    /// Load config from the standard location or return defaults
    pub fn load() -> Self {
        if let Some(path) = Self::config_path() {
            if path.exists() {
                if let Ok(content) = fs::read_to_string(&path) {
                    if let Ok(config) = toml::from_str(&content) {
                        return config;
                    }
                }
            }
        }
        Self::default()
    }

    /// Get the config file path (~/.config/termtitle/config.toml)
    pub fn config_path() -> Option<PathBuf> {
        BaseDirs::new().map(|dirs| {
            dirs.home_dir()
                .join(".config")
                .join("termtitle")
                .join("config.toml")
        })
    }

    /// Create default config file if it doesn't exist
    pub fn create_default_if_missing() -> std::io::Result<bool> {
        if let Some(path) = Self::config_path() {
            if !path.exists() {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let default_config = Self::default_config_content();
                fs::write(&path, default_config)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Get the default config file content as a string
    fn default_config_content() -> String {
        r#"# termtitle configuration
# See: https://github.com/user/termtitle for documentation

# Timeout for shell_command rules (milliseconds)
shell_timeout_ms = 500

# Title when no rules match (supports template variables)
fallback_title = "{dir}"

# Default targets when rule doesn't specify
# Options: "window", "tab", "both", "session"
default_targets = ["both"]

# Rules are evaluated in order, first match wins

[[rules]]
type = "package_json"
scope = "ancestors"
name = "package.json"

[[rules]]
type = "cargo_toml"
scope = "ancestors"
name = "Cargo.toml"

[[rules]]
type = "git_repo"
template = "{repo}:{branch}"
name = "git repo"

[[rules]]
type = "directory_name"
scope = "current"
name = "directory"
"#
        .to_string()
    }

    /// Parse targets from config strings to TitleTarget
    pub fn parse_targets(&self, rule_targets: Option<&Vec<String>>) -> Vec<TitleTarget> {
        let target_strings = rule_targets.unwrap_or(&self.default_targets);
        target_strings
            .iter()
            .filter_map(|s| TitleTarget::from_str(s))
            .collect()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shell_timeout_ms: default_shell_timeout(),
            fallback_title: default_fallback_title(),
            default_targets: default_targets(),
            rules: default_rules(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.shell_timeout_ms, 500);
        assert_eq!(config.fallback_title, "{dir}");
        assert_eq!(config.default_targets, vec!["both"]);
        assert!(!config.rules.is_empty());
    }

    #[test]
    fn test_parse_config() {
        let toml = r#"
shell_timeout_ms = 200
fallback_title = "test"

[[rules]]
type = "directory_name"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        assert_eq!(config.shell_timeout_ms, 200);
        assert_eq!(config.fallback_title, "test");
        assert_eq!(config.rules.len(), 1);
    }
}
