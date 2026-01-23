//! Rule types and evaluation logic.

use std::path::Path;

use crate::config::{Config, RuleConfig};
use crate::osc::TitleTarget;
use crate::providers::{self, ProviderResult, Scope};
use crate::template::interpolate;

/// Result of evaluating rules
#[derive(Debug)]
pub struct EvalResult {
    /// The title to set
    pub title: String,
    /// The targets to set the title on
    pub targets: Vec<TitleTarget>,
    /// The rule that matched (for debugging)
    pub matched_rule: String,
    /// The directory where the match was found
    pub matched_dir: String,
}

/// Get the default template for a rule type
fn default_template_for(rule_type: &str) -> &'static str {
    match rule_type {
        "package_json" | "cargo_toml" => "{name}",
        "git_repo" => "{repo}:{branch}",
        "directory_name" => "{dir}",
        "shell_command" | "env_var" => "{value}",
        "file_exists" => "{dir}",
        _ => "{dir}",
    }
}

/// Evaluate rules and return the title to set
pub fn evaluate(config: &Config, cwd: &Path) -> EvalResult {
    for rule in &config.rules {
        if let Some(result) = evaluate_rule(config, rule, cwd) {
            let default_template = default_template_for(&rule.rule_type);
            let template = rule.template.as_deref().unwrap_or(default_template);
            let title = interpolate(template, &result.vars);
            let targets = config.parse_targets(rule.targets.as_ref());
            let rule_name = rule.name.clone().unwrap_or_else(|| rule.rule_type.clone());

            return EvalResult {
                title,
                targets,
                matched_rule: rule_name,
                matched_dir: result.matched_dir,
            };
        }
    }

    // Fallback: use directory name with fallback template
    let dir_name = cwd
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("~")
        .to_string();

    let vars = crate::template::vars_builder().dir(&dir_name).build();
    let title = interpolate(&config.fallback_title, &vars);
    let targets = config.parse_targets(None);

    EvalResult {
        title,
        targets,
        matched_rule: "fallback".to_string(),
        matched_dir: cwd.to_string_lossy().to_string(),
    }
}

/// Evaluate a single rule
fn evaluate_rule(config: &Config, rule: &RuleConfig, cwd: &Path) -> Option<ProviderResult> {
    let scope = rule
        .scope
        .as_deref()
        .map(Scope::from_str)
        .unwrap_or(Scope::Ancestors);

    match rule.rule_type.as_str() {
        "package_json" => providers::package_json::evaluate(cwd, scope, rule.field.as_deref()),

        "cargo_toml" => providers::cargo_toml::evaluate(cwd, scope, rule.field.as_deref()),

        "git_repo" => {
            let include_branch = rule.include_branch.unwrap_or(true);
            providers::git::evaluate(cwd, include_branch)
        }

        "file_exists" => {
            let filename = rule.filename.as_deref()?;
            let use_content = rule.use_content.unwrap_or(false);
            providers::file_exists::evaluate(cwd, scope, filename, use_content)
        }

        "shell_command" => {
            let command = rule.command.as_deref()?;
            let timeout = rule.timeout_ms.unwrap_or(config.shell_timeout_ms);
            providers::shell_command::evaluate(cwd, command, timeout)
        }

        "directory_name" => providers::directory_name::evaluate(cwd, scope),

        "env_var" => {
            let var_name = rule.env_name.as_deref()?;
            providers::env_var::evaluate(cwd, var_name)
        }

        _ => None,
    }
}

/// Inspect all rules and return debug info
pub fn inspect(config: &Config, cwd: &Path) -> Vec<InspectResult> {
    let mut results = Vec::new();

    for (idx, rule) in config.rules.iter().enumerate() {
        let rule_name = rule.name.clone().unwrap_or_else(|| rule.rule_type.clone());
        let provider_result = evaluate_rule(config, rule, cwd);

        let (matched, title, matched_dir) = if let Some(ref result) = provider_result {
            let default_template = default_template_for(&rule.rule_type);
            let template = rule.template.as_deref().unwrap_or(default_template);
            let title = interpolate(template, &result.vars);
            (true, Some(title), Some(result.matched_dir.clone()))
        } else {
            (false, None, None)
        };

        results.push(InspectResult {
            index: idx,
            rule_type: rule.rule_type.clone(),
            rule_name,
            matched,
            title,
            matched_dir,
        });
    }

    results
}

/// Debug info for a single rule
#[derive(Debug)]
pub struct InspectResult {
    pub index: usize,
    pub rule_type: String,
    pub rule_name: String,
    pub matched: bool,
    pub title: Option<String>,
    pub matched_dir: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_fallback_to_directory() {
        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![], // No rules
        };

        let tmp = TempDir::new().unwrap();
        let result = evaluate(&config, tmp.path());
        assert_eq!(result.matched_rule, "fallback");
    }
}
