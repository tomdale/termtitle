//! Rule types and evaluation logic.

use std::path::Path;
use std::collections::{HashMap, HashSet};

use crate::config::{Config, RuleConfig};
use crate::osc::TitleTarget;
use crate::providers::{self, ProviderResult, Search};
use crate::template::{extract_path_placeholders, interpolate};

/// Result of evaluating rules
#[derive(Debug)]
pub struct EvalResult {
    /// Map from target to its specific title
    /// Allows different targets to have different titles
    pub target_titles: HashMap<TitleTarget, String>,
    /// The first rule that matched (for debugging/reporting)
    pub first_matched_rule: String,
    /// The directory of the first match
    pub first_matched_dir: String,
    /// Track which rules contributed to which targets (for inspect/debugging)
    #[cfg(debug_assertions)]
    pub target_sources: HashMap<TitleTarget, String>,
    /// For compound rules: which components matched (None for simple rules)
    pub matched_components: Option<Vec<String>>,
    /// All template variables (including namespaced vars for compound rules)
    vars: HashMap<String, String>,
}

impl EvalResult {
    /// Check if this result is from a compound rule
    pub fn is_compound(&self) -> bool {
        self.matched_components.is_some()
    }

    /// Get the list of matched components (empty if not a compound rule)
    pub fn get_matched_components(&self) -> Vec<String> {
        self.matched_components.clone().unwrap_or_default()
    }

    /// Get the template variables used to generate the title
    pub fn vars(&self) -> &HashMap<String, String> {
        &self.vars
    }
}

/// Test-only accessor methods for EvalResult
#[cfg(test)]
impl EvalResult {
    /// Get a variable by key, supporting both namespaced and flat access
    pub fn get_var(&self, key: &str) -> Option<&String> {
        self.vars.get(key)
    }

    /// Get all variables for a specific component (compound rules only)
    /// Returns variables with the component prefix stripped
    pub fn get_component_vars(&self, component_name: &str) -> HashMap<String, String> {
        let prefix = format!("{}.", component_name);
        self.vars
            .iter()
            .filter_map(|(k, v)| {
                k.strip_prefix(&prefix).map(|stripped| (stripped.to_string(), v.clone()))
            })
            .collect()
    }

    /// Get all variables (for template interpolation or debugging)
    pub fn get_all_vars(&self) -> &HashMap<String, String> {
        &self.vars
    }

    /// Get targets that were set (keys of target_titles map)
    pub fn targets(&self) -> Vec<TitleTarget> {
        self.target_titles.keys().copied().collect()
    }

    /// Get a single unified title (for backward compatibility or simple cases)
    /// Returns the first title in target_titles, or None if empty.
    pub fn unified_title(&self) -> Option<&str> {
        if self.target_titles.is_empty() {
            return None;
        }
        let first_title = self.target_titles.values().next()?;
        Some(first_title)
    }
}

/// Get the default template for a rule type
fn default_template_for(rule_type: &str) -> &'static str {
    match rule_type {
        "json" | "toml" => "{value}",
        "git_repo" => "{repo}:{branch}",
        "directory_name" => "{dir}",
        "shell_command" | "env_var" => "{value}",
        "file_exists" => "{dir}",
        "compound" => "{dir}", // Fallback, compound rules should always specify template
        _ => "{dir}",
    }
}

/// Infer rule type from filename extension
fn infer_type_from_filename(filename: &str) -> Option<&'static str> {
    if filename.ends_with(".json") {
        Some("json")
    } else if filename.ends_with(".toml") {
        Some("toml")
    } else {
        None
    }
}

/// Resolve the effective rule type, inferring from filename if needed
fn resolve_rule_type(rule: &RuleConfig) -> Option<String> {
    // If explicit type is provided, use it
    if let Some(ref t) = rule.rule_type {
        return Some(t.clone());
    }

    // Try to infer from filename extension
    if let Some(ref filename) = rule.filename {
        if let Some(inferred) = infer_type_from_filename(filename) {
            return Some(inferred.to_string());
        }
    }

    // Cannot determine type
    None
}

/// Check if a specific target is already satisfied
fn is_target_satisfied(target: TitleTarget, satisfied: &HashSet<TitleTarget>) -> bool {
    match target {
        TitleTarget::Both => {
            // "both" is satisfied if either "both" is already set,
            // OR both window and tab are individually set
            satisfied.contains(&TitleTarget::Both)
                || (satisfied.contains(&TitleTarget::Window)
                    && satisfied.contains(&TitleTarget::Tab))
        }
        TitleTarget::Window => {
            satisfied.contains(&TitleTarget::Window)
                || satisfied.contains(&TitleTarget::Both)
        }
        TitleTarget::Tab => {
            satisfied.contains(&TitleTarget::Tab)
                || satisfied.contains(&TitleTarget::Both)
        }
    }
}

/// Check if all possible targets have been satisfied
fn all_targets_satisfied(satisfied: &HashSet<TitleTarget>) -> bool {
    // All targets are satisfied when we have window and tab covered
    satisfied.contains(&TitleTarget::Both)
        || (satisfied.contains(&TitleTarget::Window)
            && satisfied.contains(&TitleTarget::Tab))
}

/// Apply a target, handling the special "both" case
fn apply_target(
    target: TitleTarget,
    title: String,
    satisfied: &mut HashSet<TitleTarget>,
    titles: &mut HashMap<TitleTarget, String>,
    #[cfg(debug_assertions)]
    sources: &mut HashMap<TitleTarget, String>,
    #[cfg(debug_assertions)]
    rule_name: String,
) {
    match target {
        TitleTarget::Both => {
            // "Both" sets both window and tab
            titles.insert(TitleTarget::Both, title.clone());
            satisfied.insert(TitleTarget::Both);
            satisfied.insert(TitleTarget::Window);
            satisfied.insert(TitleTarget::Tab);

            #[cfg(debug_assertions)]
            {
                sources.insert(TitleTarget::Both, rule_name.clone());
                sources.insert(TitleTarget::Window, rule_name.clone());
                sources.insert(TitleTarget::Tab, rule_name);
            }
        }
        _ => {
            // Regular target
            titles.insert(target, title);
            satisfied.insert(target);

            #[cfg(debug_assertions)]
            sources.insert(target, rule_name);
        }
    }
}

/// Evaluate rules and return the title to set
pub fn evaluate(config: &Config, cwd: &Path) -> EvalResult {
    let mut satisfied_targets: HashSet<TitleTarget> = HashSet::new();
    let mut target_titles: HashMap<TitleTarget, String> = HashMap::new();

    #[cfg(debug_assertions)]
    let mut target_sources: HashMap<TitleTarget, String> = HashMap::new();

    let mut first_matched_rule: Option<String> = None;
    let mut first_matched_dir: Option<String> = None;
    let mut first_matched_components: Option<Vec<String>> = None;
    let mut first_vars: Option<HashMap<String, String>> = None;

    for rule in &config.rules {
        if let Some((result, matched_components)) = evaluate_rule_with_components(config, rule, cwd) {
            let rule_targets = config.parse_targets(rule.targets.as_ref());

            // Filter to only unsatisfied targets
            let unsatisfied: Vec<TitleTarget> = rule_targets
                .into_iter()
                .filter(|t| !is_target_satisfied(*t, &satisfied_targets))
                .collect();

            if unsatisfied.is_empty() {
                continue;  // This rule has no targets to satisfy, skip
            }

            // Generate title for this rule
            let effective_type = resolve_rule_type(rule).unwrap_or_default();
            let default_template = default_template_for(&effective_type);
            let template = rule.template.as_deref().unwrap_or(default_template);
            let title = interpolate(template, &result.vars);

            // Track first match
            let rule_name = rule.name.clone()
                .unwrap_or_else(|| effective_type.clone());

            if first_matched_rule.is_none() {
                first_matched_rule = Some(rule_name.clone());
                first_matched_dir = Some(result.matched_dir.clone());
                first_matched_components = matched_components.clone();
                first_vars = Some(result.vars.clone());
            }

            // Apply to all unsatisfied targets
            for target in unsatisfied {
                apply_target(
                    target,
                    title.clone(),
                    &mut satisfied_targets,
                    &mut target_titles,
                    #[cfg(debug_assertions)]
                    &mut target_sources,
                    #[cfg(debug_assertions)]
                    rule_name.clone(),
                );
            }

            // Early exit optimization
            if all_targets_satisfied(&satisfied_targets) {
                break;
            }
        }
    }

    // Apply fallback for any unsatisfied targets
    if !all_targets_satisfied(&satisfied_targets) {
        let default_targets = config.parse_targets(None);
        let unsatisfied_defaults: Vec<TitleTarget> = default_targets
            .into_iter()
            .filter(|t| !is_target_satisfied(*t, &satisfied_targets))
            .collect();

        if !unsatisfied_defaults.is_empty() {
            let dir_name = cwd
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("~")
                .to_string();
            let vars = crate::template::vars_builder().dir(&dir_name).build();
            let fallback_title = interpolate(&config.fallback_title, &vars);

            // Store vars if we haven't matched any rules yet
            if first_vars.is_none() {
                first_vars = Some(vars);
            }

            for target in unsatisfied_defaults {
                apply_target(
                    target,
                    fallback_title.clone(),
                    &mut satisfied_targets,
                    &mut target_titles,
                    #[cfg(debug_assertions)]
                    &mut target_sources,
                    #[cfg(debug_assertions)]
                    "fallback".to_string(),
                );
            }
        }
    }

    EvalResult {
        target_titles,
        first_matched_rule: first_matched_rule
            .unwrap_or_else(|| "fallback".to_string()),
        first_matched_dir: first_matched_dir
            .unwrap_or_else(|| cwd.to_string_lossy().to_string()),
        #[cfg(debug_assertions)]
        target_sources,
        matched_components: first_matched_components,
        vars: first_vars.unwrap_or_default(),
    }
}

/// Evaluate a single rule, returning result and matched components (if compound)
fn evaluate_rule_with_components(
    config: &Config,
    rule: &RuleConfig,
    cwd: &Path,
) -> Option<(ProviderResult, Option<Vec<String>>)> {
    // Handle compound rules
    if rule.rule_type.as_deref() == Some("compound") {
        return evaluate_compound_rule(config, rule, cwd);
    }

    // Simple rules return None for matched_components
    evaluate_rule(config, rule, cwd).map(|result| (result, None))
}

/// Evaluate a compound rule by merging multiple component results
fn evaluate_compound_rule(
    config: &Config,
    rule: &RuleConfig,
    cwd: &Path,
) -> Option<(ProviderResult, Option<Vec<String>>)> {
    let components = rule.components.as_ref()?;
    let require_all = rule.require_all.unwrap_or(false);

    let mut merged_vars = std::collections::HashMap::new();
    let mut deepest_dir = cwd.to_string_lossy().to_string();
    let mut matched_components = Vec::new();

    // Evaluate each component
    for (component_name, component_rule) in components {
        if let Some(component_result) = evaluate_rule(config, component_rule, cwd) {
            matched_components.push(component_name.clone());

            // Namespace all variables
            for (key, value) in component_result.vars {
                let namespaced_key = format!("{}.{}", component_name, key);
                merged_vars.insert(namespaced_key, value);
            }

            // Track deepest directory (most specific match)
            if component_result.matched_dir.len() > deepest_dir.len() {
                deepest_dir = component_result.matched_dir;
            }
        } else if require_all {
            // If require_all and any component fails, entire rule fails
            return None;
        }
        // else: partial match allowed, continue
    }

    // Check if we matched at least one component
    if matched_components.is_empty() {
        return None;
    }

    Some((
        ProviderResult {
            matched_dir: deepest_dir,
            vars: merged_vars,
        },
        Some(matched_components),
    ))
}

/// Evaluate a single rule
fn evaluate_rule(config: &Config, rule: &RuleConfig, cwd: &Path) -> Option<ProviderResult> {
    let search = rule
        .search
        .as_deref()
        .map(Search::from_str)
        .unwrap_or(Search::Up);

    // Resolve the effective rule type, inferring from filename if needed
    let effective_type = resolve_rule_type(rule)?;

    match effective_type.as_str() {
        "git_repo" => {
            let include_branch = rule.include_branch.unwrap_or(true);
            providers::git::evaluate(cwd, include_branch)
        }

        "file_exists" => {
            let filename = rule.filename.as_deref()?;
            let use_content = rule.use_content.unwrap_or(false);
            providers::file_exists::evaluate(cwd, search, filename, use_content)
        }

        "shell_command" => {
            let command = rule.command.as_deref()?;
            let timeout = rule.timeout_ms.unwrap_or(config.shell_timeout_ms);
            providers::shell_command::evaluate(cwd, command, timeout)
        }

        "directory_name" => providers::directory_name::evaluate(cwd, search),

        "env_var" => {
            let var_name = rule.env_name.as_deref()?;
            providers::env_var::evaluate(cwd, var_name)
        }

        "json" => {
            let filename = rule.filename.as_deref()?;
            let template = rule.template.as_deref();
            let has_path_placeholders = template
                .map(|t| !extract_path_placeholders(t).is_empty())
                .unwrap_or(false);

            if has_path_placeholders {
                // Template mode: extract paths from template placeholders
                providers::structured_file::evaluate_with_template(
                    cwd,
                    search,
                    filename,
                    Some("json"),
                    rule.path.as_deref(),
                    template,
                )
            } else {
                // Legacy mode: single path extraction
                let path = rule.path.as_deref().unwrap_or("name");
                providers::structured_file::evaluate(cwd, search, filename, Some("json"), path)
            }
        }

        "toml" => {
            let filename = rule.filename.as_deref()?;
            let template = rule.template.as_deref();
            let has_path_placeholders = template
                .map(|t| !extract_path_placeholders(t).is_empty())
                .unwrap_or(false);

            if has_path_placeholders {
                // Template mode: extract paths from template placeholders
                providers::structured_file::evaluate_with_template(
                    cwd,
                    search,
                    filename,
                    Some("toml"),
                    rule.path.as_deref(),
                    template,
                )
            } else {
                // Legacy mode: single path extraction
                let path = rule.path.as_deref().unwrap_or("name");
                providers::structured_file::evaluate(cwd, search, filename, Some("toml"), path)
            }
        }

        _ => None,
    }
}

/// Inspect all rules and return debug info
pub fn inspect(config: &Config, cwd: &Path) -> Vec<InspectResult> {
    let mut results = Vec::new();

    for (idx, rule) in config.rules.iter().enumerate() {
        let effective_type = resolve_rule_type(rule).unwrap_or_else(|| "unknown".to_string());
        let rule_name = rule.name.clone().unwrap_or_else(|| effective_type.clone());

        // Handle compound rules specially for detailed component inspection
        let component_details = if rule.rule_type.as_deref() == Some("compound") {
            Some(inspect_compound_rule(config, rule, cwd))
        } else {
            None
        };

        let provider_result_with_components = evaluate_rule_with_components(config, rule, cwd);

        let (matched, title, matched_dir) = if let Some((ref result, _)) = provider_result_with_components {
            let default_template = default_template_for(&effective_type);
            let template = rule.template.as_deref().unwrap_or(default_template);
            let title = interpolate(template, &result.vars);
            (true, Some(title), Some(result.matched_dir.clone()))
        } else {
            (false, None, None)
        };

        results.push(InspectResult {
            index: idx,
            rule_type: effective_type,
            rule_name,
            matched,
            title,
            matched_dir,
            component_details,
        });
    }

    results
}

/// Inspect component details for a compound rule
fn inspect_compound_rule(config: &Config, rule: &RuleConfig, cwd: &Path) -> Vec<ComponentInspect> {
    let mut details = Vec::new();

    if let Some(components) = &rule.components {
        for (component_name, component_rule) in components {
            if let Some(result) = evaluate_rule(config, component_rule, cwd) {
                details.push(ComponentInspect {
                    name: component_name.clone(),
                    matched: true,
                    vars: Some(result.vars),
                });
            } else {
                details.push(ComponentInspect {
                    name: component_name.clone(),
                    matched: false,
                    vars: None,
                });
            }
        }
    }

    details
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
    /// For compound rules: component match details
    pub component_details: Option<Vec<ComponentInspect>>,
}

/// Debug info for a compound rule component
#[derive(Debug)]
pub struct ComponentInspect {
    pub name: String,
    pub matched: bool,
    pub vars: Option<std::collections::HashMap<String, String>>,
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
        assert_eq!(result.first_matched_rule, "fallback");
        assert_eq!(result.target_titles.len(), 1);
        assert!(result.target_titles.contains_key(&TitleTarget::Both));
    }

    #[test]
    fn test_eval_result_simple_rule() {
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "test-project".to_string());
        vars.insert("dir".to_string(), "mydir".to_string());

        let mut target_titles = HashMap::new();
        target_titles.insert(TitleTarget::Both, "test-project".to_string());

        let result = EvalResult {
            target_titles,
            first_matched_rule: "json".to_string(),
            first_matched_dir: "/home/user/project".to_string(),
            #[cfg(debug_assertions)]
            target_sources: HashMap::new(),
            matched_components: None,
            vars: vars.clone(),
        };

        // Test simple rule detection
        assert!(!result.is_compound());
        assert_eq!(result.get_matched_components(), Vec::<String>::new());

        // Test variable access
        assert_eq!(result.get_var("name"), Some(&"test-project".to_string()));
        assert_eq!(result.get_var("dir"), Some(&"mydir".to_string()));
        assert_eq!(result.get_var("missing"), None);

        // Test get_all_vars
        assert_eq!(result.get_all_vars(), &vars);

        // Test targets()
        assert_eq!(result.targets().len(), 1);
        assert!(result.targets().contains(&TitleTarget::Both));

        // Test unified_title()
        assert_eq!(result.unified_title(), Some("test-project"));
    }

    #[test]
    fn test_eval_result_compound_rule() {
        let mut vars = HashMap::new();
        vars.insert("package.name".to_string(), "my-app".to_string());
        vars.insert("package.version".to_string(), "1.0.0".to_string());
        vars.insert("git.branch".to_string(), "main".to_string());
        vars.insert("git.repo".to_string(), "my-app".to_string());

        let mut target_titles = HashMap::new();
        target_titles.insert(TitleTarget::Both, "my-app [main]".to_string());

        let result = EvalResult {
            target_titles,
            first_matched_rule: "project-with-branch".to_string(),
            first_matched_dir: "/home/user/my-app".to_string(),
            #[cfg(debug_assertions)]
            target_sources: HashMap::new(),
            matched_components: Some(vec!["package".to_string(), "git".to_string()]),
            vars: vars.clone(),
        };

        // Test compound rule detection
        assert!(result.is_compound());
        assert_eq!(result.get_matched_components(), vec!["package", "git"]);

        // Test namespaced variable access
        assert_eq!(result.get_var("package.name"), Some(&"my-app".to_string()));
        assert_eq!(result.get_var("git.branch"), Some(&"main".to_string()));

        // Test component variable extraction
        let package_vars = result.get_component_vars("package");
        assert_eq!(package_vars.len(), 2);
        assert_eq!(package_vars.get("name"), Some(&"my-app".to_string()));
        assert_eq!(package_vars.get("version"), Some(&"1.0.0".to_string()));

        let git_vars = result.get_component_vars("git");
        assert_eq!(git_vars.len(), 2);
        assert_eq!(git_vars.get("branch"), Some(&"main".to_string()));
        assert_eq!(git_vars.get("repo"), Some(&"my-app".to_string()));

        // Test non-existent component
        let missing_vars = result.get_component_vars("missing");
        assert!(missing_vars.is_empty());
    }

    #[test]
    fn test_multi_target_single_rule_sets_all_targets() {
        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![
                RuleConfig {
                    rule_type: Some("directory_name".to_string()),
                    search: Some("current".to_string()),
                    targets: Some(vec!["window".to_string(), "tab".to_string()]),
                    template: None,
                    name: None,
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
                }
            ],
        };

        let tmp = TempDir::new().unwrap();
        let result = evaluate(&config, tmp.path());

        assert_eq!(result.target_titles.len(), 2);
        assert!(result.target_titles.contains_key(&TitleTarget::Window));
        assert!(result.target_titles.contains_key(&TitleTarget::Tab));
    }

    #[test]
    fn test_multi_target_partial_match_skips_satisfied_targets() {
        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![
                RuleConfig {
                    rule_type: Some("directory_name".to_string()),
                    search: Some("current".to_string()),
                    targets: Some(vec!["window".to_string()]),
                    template: Some("FIRST".to_string()),
                    name: None,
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
                RuleConfig {
                    rule_type: Some("directory_name".to_string()),
                    search: Some("current".to_string()),
                    targets: Some(vec!["window".to_string(), "tab".to_string()]),
                    template: Some("SECOND".to_string()),
                    name: None,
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
                }
            ],
        };

        let tmp = TempDir::new().unwrap();
        let result = evaluate(&config, tmp.path());

        // Window should be "FIRST" (from first rule)
        // Tab should be "SECOND" (from second rule, window was already satisfied)
        assert_eq!(result.target_titles.get(&TitleTarget::Window).unwrap(), "FIRST");
        assert_eq!(result.target_titles.get(&TitleTarget::Tab).unwrap(), "SECOND");
    }
}
