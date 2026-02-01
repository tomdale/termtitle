//! User configuration loading and management.

use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::osc::TitleTarget;

/// Rule types that support the `search` config option.
/// These are rule types that involve searching for files in the directory hierarchy.
const SEARCH_SUPPORTED_TYPES: &[&str] = &["file_exists", "json", "toml"];

/// Infer rule type from filename extension
pub fn infer_type_from_filename(filename: &str) -> Option<&'static str> {
    if filename.ends_with(".json") {
        Some("json")
    } else if filename.ends_with(".toml") {
        Some("toml")
    } else {
        None
    }
}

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
            filename: Some("package.json".to_string()),
            command: None,
            timeout_ms: None,
            env_name: None,
            path: Some("name".to_string()),
            paths: None,
            components: None,
            require_all: None,
        },
        RuleConfig {
            rule_type: None, // Inferred from filename
            search: None, // Default: "up"
            template: None,
            targets: None,
            name: Some("Cargo.toml".to_string()),
            filename: Some("Cargo.toml".to_string()),
            command: None,
            timeout_ms: None,
            env_name: None,
            path: Some("package.name".to_string()),
            paths: None,
            components: None,
            require_all: None,
        },
        RuleConfig {
            rule_type: Some("git".to_string()),
            search: None,
            template: Some("{repo}:{branch}".to_string()),
            targets: None,
            name: Some("git repo".to_string()),
            filename: None,
            command: None,
            timeout_ms: None,
            env_name: None,
            path: None,
            paths: None,
            components: None,
            require_all: None,
        },
        RuleConfig {
            rule_type: Some("directory_name".to_string()),
            search: None,
            template: None,
            targets: None,
            name: Some("directory".to_string()),
            filename: None,
            command: None,
            timeout_ms: None,
            env_name: None,
            path: None,
            paths: None,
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

    /// Filename to check (for file_exists)
    pub filename: Option<String>,

    /// Shell command to run (for shell_command)
    pub command: Option<String>,

    /// Timeout override for shell_command
    pub timeout_ms: Option<u64>,

    /// Environment variable name (for env_var)
    #[serde(rename = "env_name")]
    pub env_name: Option<String>,

    /// Path expression into the structure (for json, toml types)
    pub path: Option<String>,

    /// Multiple paths for file accessor mode (for json, toml types)
    /// All specified paths must exist with non-empty values for component to match
    pub paths: Option<Vec<String>>,

    /// Component rules for compound types (nested rules with namespaced variables)
    #[serde(default)]
    pub components: Option<HashMap<String, RuleConfig>>,

    /// Require all components to match (compound rules only, default: false)
    /// If false, partial matches are allowed (missing vars become empty)
    #[serde(default)]
    pub require_all: Option<bool>,
}

impl Config {
    /// Load config from the standard location or return defaults.
    /// Returns an error if the config file exists but is invalid or fails validation.
    pub fn load() -> Result<Self, String> {
        if let Some(path) = Self::config_path() {
            if path.exists() {
                let content = fs::read_to_string(&path)
                    .map_err(|e| format!("failed to read config: {}", e))?;
                let config: Config = toml::from_str(&content)
                    .map_err(|e| format!("failed to parse config: {}", e))?;
                config.validate()?;
                return Ok(config);
            }
        }
        Ok(Self::default())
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

    /// Validate the configuration, returning an error if invalid
    pub fn validate(&self) -> Result<(), String> {
        for (idx, rule) in self.rules.iter().enumerate() {
            Self::validate_search_option(rule, idx)?;
        }
        Ok(())
    }

    /// Validate that `search` is only used with rule types that support it
    fn validate_search_option(rule: &RuleConfig, index: usize) -> Result<(), String> {
        // Skip if no search option specified (still validate compound components)
        if rule.search.is_none() {
            return Self::validate_compound_components(rule, index);
        }

        // Resolve effective type (may be inferred from filename)
        let effective_type = rule
            .rule_type
            .as_deref()
            .or_else(|| rule.filename.as_deref().and_then(infer_type_from_filename));

        if let Some(rule_type) = effective_type {
            if !SEARCH_SUPPORTED_TYPES.contains(&rule_type) {
                let fallback_name = format!("#{}", index + 1);
                let rule_name = rule.name.as_deref().unwrap_or(&fallback_name);
                return Err(format!(
                    "rule '{}' (type '{}') specifies 'search' but this rule type doesn't support it. \
                     Only file_exists, json, and toml rules support the 'search' option.",
                    rule_name, rule_type
                ));
            }
        }

        // Also validate compound rule components
        Self::validate_compound_components(rule, index)
    }

    /// Validate components within compound rules
    fn validate_compound_components(rule: &RuleConfig, index: usize) -> Result<(), String> {
        let Some(ref components) = rule.components else {
            return Ok(());
        };

        for (comp_name, comp_rule) in components {
            if comp_rule.search.is_none() {
                continue;
            }

            let comp_type = comp_rule
                .rule_type
                .as_deref()
                .or_else(|| comp_rule.filename.as_deref().and_then(infer_type_from_filename));

            if let Some(rule_type) = comp_type {
                if !SEARCH_SUPPORTED_TYPES.contains(&rule_type) {
                    let fallback_name = format!("#{}", index + 1);
                    let rule_name = rule.name.as_deref().unwrap_or(&fallback_name);
                    return Err(format!(
                        "component '{}' in rule '{}' (type '{}') specifies 'search' but this rule type doesn't support it. \
                         Only file_exists, json, and toml rules support the 'search' option.",
                        comp_name, rule_name, rule_type
                    ));
                }
            }
        }

        Ok(())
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
type = "git"
template = "{repo}:{branch}"
name = "git repo"
# Available variables: {repo}, {branch}, {commit}, {status}, {remote}, {upstream}

[[rules]]
type = "directory_name"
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
#   type = "git"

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
#   type = "git"
#
#   [rules.components.dir]
#   type = "directory_name"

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
#   type = "git"

# ============================================================================
# ADVANCED TEMPLATE SYNTAX (conditional segments, fallbacks, modifiers)
# ============================================================================

# --- Conditional Segments ---
# Use { segment } syntax (space after brace) to hide segments when variables are missing.
# This is cleaner than require_all for optional decorative elements.
#
# [[rules]]
# type = "compound"
# name = "project-with-optional-branch"
# template = "{pkg.name}{ ({git.branch})}{ • v{pkg.version}}"
# require_all = false
#
#   [rules.components.pkg]
#   filename = "package.json"
#   paths = ["name", "version"]  # Component matches only if both exist
#
#   [rules.components.git]
#   type = "git"
#
# Output when all match: "myapp (main) • v1.2.3"
# Output without git:    "myapp • v1.2.3"
# Output without version: "myapp (main)"
# Output only pkg.name:  "myapp"

# --- Fallback Values ---
# Use {var:fallback} syntax to provide default values when variables are missing.
# Useful for environment-specific configurations.
#
# [[rules]]
# type = "compound"
# name = "service-with-defaults"
# template = "{pkg.name} • {env:production}{ • {region:us-east-1}}"
# require_all = false
#
#   [rules.components.pkg]
#   filename = "package.json"
#   paths = ["name"]
#
#   [rules.components.env]
#   type = "env_var"
#   env_name = "NODE_ENV"
#
#   [rules.components.region]
#   type = "env_var"
#   env_name = "AWS_REGION"
#
# Output with vars:    "api • development • us-west-2"
# Output without vars: "api • production • us-east-1"

# --- Format Modifiers ---
# Use {var|modifier:arg} syntax to transform values inline.
# Available modifiers: truncate, upper, lower, title, icon, prefix, suffix
#
# Example 4a: Truncate long names
# [[rules]]
# type = "compound"
# name = "truncated-display"
# template = "{pkg.name|truncate:20}{ [{git.branch|truncate:10}]}"
# require_all = false
#
#   [rules.components.pkg]
#   filename = "package.json"
#   paths = ["name"]
#
#   [rules.components.git]
#   type = "git"
#
# Output: "my-very-long-proj... [feature/ab...]"

# Example 4b: Icon mapping for status indicators
# [[rules]]
# type = "compound"
# name = "health-indicator"
# template = "{pkg.name}{ • {health|icon:healthy=✓,degraded=⚠,down=✗}}"
# require_all = false
#
#   [rules.components.pkg]
#   filename = "package.json"
#   paths = ["name"]
#
#   [rules.components.health]
#   type = "shell_command"
#   command = "curl -sf http://localhost:8080/health | jq -r .status"
#   timeout_ms = 100
#
# Output when healthy: "api-server • ✓"
# Output when degraded: "api-server • ⚠"
# Output when down/timeout: "api-server"

# Example 4c: Case transformations
# [[rules]]
# type = "compound"
# name = "formatted-context"
# template = "{pkg.name|upper}{ - {env|title:production}}"
# require_all = false
#
#   [rules.components.pkg]
#   filename = "package.json"
#   paths = ["name"]
#
#   [rules.components.env]
#   type = "env_var"
#   env_name = "NODE_ENV"
#
# Output: "MYAPP - Production"

# --- File Accessor Mode (Multiple Paths) ---
# Use 'paths' array instead of 'path' to extract multiple fields from same file.
# The component matches ONLY if ALL specified paths exist with non-empty values.
#
# Example 5a: Strict multi-field extraction
# [[rules]]
# type = "compound"
# name = "full-package-info"
# template = "{pkg.name} v{pkg.version}"
# require_all = true  # Rule skipped if component fails
#
#   [rules.components.pkg]
#   filename = "package.json"
#   paths = ["name", "version"]  # BOTH must exist for component to match
#
# Matches: package.json with both name AND version
# Skips: package.json missing version or name

# Example 5b: Optional author with fallback chain
# First try with author, fall back to basic info if author missing
# [[rules]]
# type = "compound"
# name = "package-with-author"
# template = "{pkg.name} v{pkg.version} by {pkg.author}"
# require_all = true
#
#   [rules.components.pkg]
#   filename = "package.json"
#   paths = ["name", "version", "author"]  # All 3 required
#
# [[rules]]
# type = "compound"
# name = "package-basic"
# template = "{pkg.name} v{pkg.version}"
# require_all = true
#
#   [rules.components.pkg]
#   filename = "package.json"
#   paths = ["name", "version"]  # Only 2 required
#
# Output with author: "myapp v1.2.3 by Alice" (first rule)
# Output without author: "myapp v1.2.3" (second rule)

# --- Mixed require_all Scenarios ---
# Combine require_all semantics with conditional segments for flexible rules.
#
# Example 6a: Flexible composition (at least one component must match)
# [[rules]]
# type = "compound"
# name = "project-flexible"
# template = "{pkg.name}{ [{git.branch}]}{ • {env}}"
# require_all = false  # Show something if ANY component matches
#
#   [rules.components.pkg]
#   filename = "package.json"
#   paths = ["name"]
#
#   [rules.components.git]
#   type = "git"
#
#   [rules.components.env]
#   type = "env_var"
#   env_name = "NODE_ENV"
#
# All match: "myapp [main] • development"
# Only pkg: "myapp"
# Only git: "[main]"
# None: Falls through to next rule

# Example 6b: Strict requirement with optional decoration
# Base info required, but decorative elements optional via conditional segments
# [[rules]]
# type = "compound"
# name = "service-strict-base"
# template = "{pkg.name} • {pkg.version}{ [{git.branch}]}{ • {env}}"
# require_all = true  # ALL components must match
#
#   [rules.components.pkg]
#   filename = "package.json"
#   paths = ["name", "version"]  # Both required
#
#   [rules.components.git]
#   type = "git"
#
#   [rules.components.env]
#   type = "env_var"
#   env_name = "NODE_ENV"
#
# This rule ONLY matches if pkg.name, pkg.version, git, AND env all present
# For partial matching, set require_all = false and rely on conditional segments

# Example 6c: Complex real-world scenario
# [[rules]]
# type = "compound"
# name = "deployment-context"
# template = "{svc.name|truncate:15}{ • {env:prod}}{ • {region}}{ • {health|icon:ok=✓,warn=⚠,err=✗}}"
# require_all = false
#
#   [rules.components.svc]
#   filename = "service.json"
#   paths = ["name"]
#
#   [rules.components.env]
#   type = "env_var"
#   env_name = "ENVIRONMENT"
#
#   [rules.components.region]
#   type = "env_var"
#   env_name = "AWS_REGION"
#
#   [rules.components.health]
#   type = "shell_command"
#   command = "health-check"
#   timeout_ms = 50
#
# Full output: "api-gateway • staging • eu-west-1 • ✓"
# Partial output: "api-gateway • prod" (only service + fallback env)
"#
        .to_string()
    }

    /// Parse targets from config strings to TitleTarget
    pub fn parse_targets(&self, rule_targets: Option<&Vec<String>>) -> Vec<TitleTarget> {
        let target_strings = rule_targets.unwrap_or(&self.default_targets);
        target_strings
            .iter()
            .filter_map(|s| TitleTarget::parse(s))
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
  type = "git"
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
        assert_eq!(git.rule_type, Some("git".to_string()));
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
                        filename: Some("package.json".to_string()),
                command: None,
                timeout_ms: None,
                env_name: None,
                path: Some("name".to_string()),
                paths: None,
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
            filename: None,
            command: None,
            timeout_ms: None,
            env_name: None,
            path: None,
            paths: None,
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

    #[test]
    fn test_validate_search_on_git_rule_fails() {
        let toml = r#"
[[rules]]
type = "git"
name = "my-git-rule"
search = "up"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.contains("my-git-rule"));
        assert!(err.contains("git"));
        assert!(err.contains("doesn't support it"));
    }

    #[test]
    fn test_validate_search_on_env_var_rule_fails() {
        let toml = r#"
[[rules]]
type = "env_var"
name = "my-env-rule"
env_name = "NODE_ENV"
search = "current"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.contains("my-env-rule"));
        assert!(err.contains("env_var"));
    }

    #[test]
    fn test_validate_search_on_shell_command_rule_fails() {
        let toml = r#"
[[rules]]
type = "shell_command"
name = "my-cmd-rule"
command = "echo hello"
search = "up"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.contains("my-cmd-rule"));
        assert!(err.contains("shell_command"));
    }

    #[test]
    fn test_validate_search_on_compound_rule_fails() {
        let toml = r#"
[[rules]]
type = "compound"
name = "my-compound"
template = "{a.dir}"
search = "up"

  [rules.components.a]
  type = "directory_name"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.contains("my-compound"));
        assert!(err.contains("compound"));
    }

    #[test]
    fn test_validate_search_on_json_rule_succeeds() {
        let toml = r#"
[[rules]]
filename = "package.json"
path = "name"
search = "up"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_search_on_toml_rule_succeeds() {
        let toml = r#"
[[rules]]
filename = "Cargo.toml"
path = "package.name"
search = "up"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_search_on_file_exists_rule_succeeds() {
        let toml = r#"
[[rules]]
type = "file_exists"
filename = "Makefile"
search = "up"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_search_on_directory_name_rule_fails() {
        // directory_name doesn't meaningfully use search - it always returns cwd
        let toml = r#"
[[rules]]
type = "directory_name"
name = "my-dir-rule"
search = "current"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.contains("my-dir-rule"));
        assert!(err.contains("directory_name"));
    }

    #[test]
    fn test_validate_compound_component_with_invalid_search_fails() {
        let toml = r#"
[[rules]]
type = "compound"
name = "my-compound"
template = "{env.value} {pkg.name}"

  [rules.components.env]
  type = "env_var"
  env_name = "NODE_ENV"
  search = "up"

  [rules.components.pkg]
  filename = "package.json"
  path = "name"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.contains("component 'env'"));
        assert!(err.contains("my-compound"));
        assert!(err.contains("env_var"));
    }

    #[test]
    fn test_validate_compound_component_with_valid_search_succeeds() {
        let toml = r#"
[[rules]]
type = "compound"
name = "my-compound"
template = "{pkg.name} [{git.branch}]"

  [rules.components.pkg]
  filename = "package.json"
  path = "name"
  search = "up"

  [rules.components.git]
  type = "git"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_rule_without_search_succeeds() {
        // Rules without search option should always pass validation
        let toml = r#"
[[rules]]
type = "git"
name = "git-rule"
template = "{repo}:{branch}"

[[rules]]
type = "env_var"
env_name = "NODE_ENV"

[[rules]]
type = "shell_command"
command = "echo hello"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_unnamed_rule_uses_index() {
        let toml = r#"
[[rules]]
type = "git"
search = "up"
"#;
        let config: Config = toml::from_str(toml).unwrap();
        let result = config.validate();
        assert!(result.is_err());
        let err = result.unwrap_err();
        // Should use "#1" as fallback name
        assert!(err.contains("#1"));
    }
}
