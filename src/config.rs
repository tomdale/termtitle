//! User configuration loading and management.

use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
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
            rule_type: None, // Inferred from filename
            search: None, // Default: "up"
            template: None,
            targets: None,
            name: Some("package.json".to_string()),
            field: None,
            include_branch: None,
            filename: Some("package.json".to_string()),
            use_content: None,
            command: None,
            timeout_ms: None,
            env_name: None,
            path: Some("name".to_string()),
            components: None,
            require_all: None,
        },
        RuleConfig {
            rule_type: None, // Inferred from filename
            search: None, // Default: "up"
            template: None,
            targets: None,
            name: Some("Cargo.toml".to_string()),
            field: None,
            include_branch: None,
            filename: Some("Cargo.toml".to_string()),
            use_content: None,
            command: None,
            timeout_ms: None,
            env_name: None,
            path: Some("package.name".to_string()),
            components: None,
            require_all: None,
        },
        RuleConfig {
            rule_type: Some("git_repo".to_string()),
            search: None,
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
            path: None,
            components: None,
            require_all: None,
        },
        RuleConfig {
            rule_type: Some("directory_name".to_string()),
            search: Some("current".to_string()),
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
            path: None,
            components: None,
            require_all: None,
        },
    ]
}

/// Configuration for a single rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleConfig {
    /// Rule type. Can be omitted when `filename` is provided and type can be
    /// inferred from the extension (.json → "json", .toml → "toml").
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub rule_type: Option<String>,

    /// Search mode: "current" or "up" (default: "up")
    pub search: Option<String>,

    /// Template for formatting output
    pub template: Option<String>,

    /// Title targets
    pub targets: Option<Vec<String>>,

    /// Debug name for inspect command
    pub name: Option<String>,

    /// Field to extract (deprecated, use `path` instead)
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

    /// Path expression into the structure (for json, toml types)
    pub path: Option<String>,

    /// Component rules for compound types (nested rules with namespaced variables)
    #[serde(default)]
    pub components: Option<HashMap<String, RuleConfig>>,

    /// Require all components to match (compound rules only, default: false)
    /// If false, partial matches are allowed (missing vars become empty)
    #[serde(default)]
    pub require_all: Option<bool>,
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
# Options: "window", "tab", "both"
default_targets = ["both"]

# Rules are evaluated in order, first match wins

# Node.js projects (type inferred from .json extension)
[[rules]]
filename = "package.json"
path = "name"
name = "package.json"
# search = "up"  # default: search up through parent directories

# Rust projects (type inferred from .toml extension)
[[rules]]
filename = "Cargo.toml"
path = "package.name"
name = "Cargo.toml"
# search = "up"  # default

[[rules]]
type = "git_repo"
template = "{repo}:{branch}"
name = "git repo"

[[rules]]
type = "directory_name"
search = "current"  # only check the current directory
name = "directory"

# ============================================================================
# ADVANCED EXAMPLES (commented out by default)
# ============================================================================

# --- Structured File Rules ---
# Read values from JSON or TOML files. Type is inferred from extension.
#
# [[rules]]
# filename = "app.json"
# path = "displayName"
# # search = "up"  # default
#
# [[rules]]
# filename = "pyproject.toml"
# path = "project.name"
# # search = "up"  # default

# --- Compound Rules ---
# Compound rules combine multiple providers into a single title.
# Each component is namespaced, so variables become {namespace.variable}.
# By default, partial matches are allowed (missing vars become empty).

# Example 1: Merge git repo and package.json info
# This creates titles like "my-app [main]" when both match,
# or just "my-app" if git isn't available
# [[rules]]
# type = "compound"
# name = "project-with-branch"
# template = "{package.name} [{git.branch}]"
# require_all = false  # Allow partial matches
#
#   [rules.components.package]
#   filename = "package.json"
#   path = "name"
#
#   [rules.components.git]
#   type = "git_repo"
#   include_branch = true

# Example 2: Rust project with git info and path context
# Creates titles like "termtitle v0.1.0 @ /Code/termtitle [main]"
# [[rules]]
# type = "compound"
# name = "rust-full-context"
# template = "{cargo.name} v{cargo.version} @ {dir.relative} [{git.branch}]"
# require_all = false
#
#   [rules.components.cargo]
#   filename = "Cargo.toml"
#   path = "package.name"
#
#   [rules.components.git]
#   type = "git_repo"
#   include_branch = true
#
#   [rules.components.dir]
#   type = "directory_name"
#   search = "current"

# Example 3: Strict matching - only show title if all components match
# Useful when you want complete context or nothing
# [[rules]]
# type = "compound"
# name = "complete-project-info"
# template = "{pkg.name} v{pkg.version} on {git.branch}"
# require_all = true  # Skip rule if any component fails
#
#   [rules.components.pkg]
#   filename = "package.json"
#   path = "name"
#
#   [rules.components.git]
#   type = "git_repo"
#   include_branch = true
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

    #[test]
    fn test_parse_compound_rule() {
        let toml = r#"
[[rules]]
type = "compound"
name = "project-with-branch"
template = "{package.name} [{git.branch}]"
require_all = false

  [rules.components.package]
  filename = "package.json"
  path = "name"
  search = "up"

  [rules.components.git]
  type = "git_repo"
  include_branch = true
"#;
        let config: Config = toml::from_str(toml).unwrap();
        assert_eq!(config.rules.len(), 1);

        let rule = &config.rules[0];
        assert_eq!(rule.rule_type, Some("compound".to_string()));
        assert_eq!(rule.name.as_deref(), Some("project-with-branch"));
        assert_eq!(rule.template.as_deref(), Some("{package.name} [{git.branch}]"));
        assert_eq!(rule.require_all, Some(false));

        let components = rule.components.as_ref().unwrap();
        assert_eq!(components.len(), 2);

        let package = components.get("package").unwrap();
        assert_eq!(package.filename.as_deref(), Some("package.json"));
        assert_eq!(package.search.as_deref(), Some("up"));

        let git = components.get("git").unwrap();
        assert_eq!(git.rule_type, Some("git_repo".to_string()));
        assert_eq!(git.include_branch, Some(true));
    }

    #[test]
    fn test_parse_compound_rule_require_all_default() {
        let toml = r#"
[[rules]]
type = "compound"
name = "test"
template = "{a.x}"

  [rules.components.a]
  type = "directory_name"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let rule = &config.rules[0];
        // require_all should default to None when not specified
        assert_eq!(rule.require_all, None);
    }

    #[test]
    fn test_serialize_compound_rule() {
        let mut components = HashMap::new();
        components.insert(
            "package".to_string(),
            RuleConfig {
                rule_type: None, // Inferred from filename
                search: Some("up".to_string()),
                template: None,
                targets: None,
                name: None,
                field: None,
                include_branch: None,
                filename: Some("package.json".to_string()),
                use_content: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: Some("name".to_string()),
                components: None,
                require_all: None,
            },
        );

        let rule = RuleConfig {
            rule_type: Some("compound".to_string()),
            search: None,
            template: Some("{package.name}".to_string()),
            targets: None,
            name: Some("test".to_string()),
            field: None,
            include_branch: None,
            filename: None,
            use_content: None,
            command: None,
            timeout_ms: None,
            env_name: None,
            path: None,
            components: Some(components),
            require_all: Some(true),
        };

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![rule],
        };

        // Serialize to TOML and back
        let toml_str = toml::to_string(&config).unwrap();
        let parsed: Config = toml::from_str(&toml_str).unwrap();

        assert_eq!(parsed.rules.len(), 1);
        let parsed_rule = &parsed.rules[0];
        assert_eq!(parsed_rule.rule_type, Some("compound".to_string()));
        assert_eq!(parsed_rule.require_all, Some(true));
        assert!(parsed_rule.components.is_some());
        assert_eq!(parsed_rule.components.as_ref().unwrap().len(), 1);
    }
}
