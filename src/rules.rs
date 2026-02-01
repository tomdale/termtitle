//! Rule types and evaluation logic.

use std::path::Path;
use std::collections::{HashMap, HashSet};

use crate::config::{Config, RuleConfig, infer_type_from_filename};
use crate::osc::TitleTarget;
use crate::providers::{self, ProviderResult, Search};
use crate::template::vars_builder;
use crate::template_ast;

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
        "git" => "{repo}:{branch}",
        "directory_name" => "{dir}",
        "shell_command" | "env_var" => "{value}",
        "file_exists" => "{dir}",
        "compound" => "{dir}", // Fallback, compound rules should always specify template
        _ => "{dir}",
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
                .filter(|t| !crate::osc::is_target_satisfied(*t, &satisfied_targets))
                .collect();

            if unsatisfied.is_empty() {
                continue;  // This rule has no targets to satisfy, skip
            }

            // Generate title for this rule
            let effective_type = resolve_rule_type(rule).unwrap_or_default();
            let default_template = default_template_for(&effective_type);
            let template = rule.template.as_deref().unwrap_or(default_template);

            // Use AST-based interpolation for all templates
            let nodes = template_ast::parse_template(template);
            let title = template_ast::interpolate_ast(&nodes, &result.vars);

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
            if crate::osc::all_targets_satisfied(&satisfied_targets) {
                break;
            }
        }
    }

    // Apply fallback for any unsatisfied targets
    if !crate::osc::all_targets_satisfied(&satisfied_targets) {
        let default_targets = config.parse_targets(None);
        let unsatisfied_defaults: Vec<TitleTarget> = default_targets
            .into_iter()
            .filter(|t| !crate::osc::is_target_satisfied(*t, &satisfied_targets))
            .collect();

        if !unsatisfied_defaults.is_empty() {
            let dir_name = cwd
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("~")
                .to_string();
            let vars = vars_builder().dir(&dir_name).build();
            let nodes = template_ast::parse_template(&config.fallback_title);
            let fallback_title = template_ast::interpolate_ast(&nodes, &vars);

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
    evaluate_rule(config, rule, cwd, None).map(|result| (result, None))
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
        if let Some(component_result) = evaluate_rule(config, component_rule, cwd, Some(component_name)) {
            matched_components.push(component_name.clone());

            // Check if variables are already namespaced (from evaluate_with_paths)
            let already_namespaced = component_result.vars.keys()
                .any(|k| k.starts_with(&format!("{}.", component_name)));

            if already_namespaced {
                // Variables already have component namespace, use as-is
                merged_vars.extend(component_result.vars);
            } else {
                // Namespace all variables
                for (key, value) in component_result.vars {
                    let namespaced_key = format!("{}.{}", component_name, key);
                    merged_vars.insert(namespaced_key, value);
                }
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

/// Helper function to evaluate structured file rules (JSON/TOML)
///
/// Consolidates the duplicate logic for JSON and TOML handling
fn evaluate_structured_file(
    cwd: &Path,
    search: Search,
    rule: &RuleConfig,
    component_name: Option<&str>,
    format_type: &str,
) -> Option<ProviderResult> {
    let filename = rule.filename.as_deref()?;

    // Check for paths field (file accessor mode for compound rules)
    if let (Some(paths), Some(comp_name)) = (&rule.paths, component_name) {
        // File accessor mode: extract multiple paths, ALL must exist with non-empty values
        return providers::structured_file::evaluate_with_paths(
            cwd,
            search,
            filename,
            Some(format_type),
            comp_name,
            paths,
        );
    }

    // Check for paths field without component name (non-compound flat paths mode)
    if let Some(paths) = &rule.paths {
        // Flat paths mode: extract multiple paths with template-aware semantics
        return providers::structured_file::evaluate_with_flat_paths(
            cwd,
            search,
            filename,
            Some(format_type),
            paths,
            rule.template.as_deref(),
        );
    }

    let template = rule.template.as_deref();
    let has_path_placeholders = template.map(|t| {
        let nodes = template_ast::parse_template(t);
        !template_ast::extract_path_variables(&nodes).is_empty()
    }).unwrap_or(false);

    if has_path_placeholders {
        // Template mode: extract paths from template placeholders
        providers::structured_file::evaluate_with_template(
            cwd,
            search,
            filename,
            Some(format_type),
            rule.path.as_deref(),
            template,
        )
    } else {
        // Legacy mode: single path extraction
        let path = rule.path.as_deref().unwrap_or("name");
        providers::structured_file::evaluate(cwd, search, filename, Some(format_type), path)
    }
}

/// Evaluate a single rule
///
/// # Arguments
/// * `config` - Global configuration
/// * `rule` - Rule configuration to evaluate
/// * `cwd` - Current working directory
/// * `component_name` - Optional component name for namespacing (used in compound rules with paths field)
fn evaluate_rule(config: &Config, rule: &RuleConfig, cwd: &Path, component_name: Option<&str>) -> Option<ProviderResult> {
    let search = rule
        .search
        .as_deref()
        .map(Search::parse)
        .unwrap_or(Search::Up);

    // Resolve the effective rule type, inferring from filename if needed
    let effective_type = resolve_rule_type(rule)?;

    match effective_type.as_str() {
        "git" => {
            providers::git::evaluate(cwd, rule.template.as_deref())
        }

        "file_exists" => {
            let filename = rule.filename.as_deref()?;
            // Auto-detect if content is needed based on template usage
            let template = rule.template.as_deref().unwrap_or(default_template_for("file_exists"));
            let nodes = template_ast::parse_template(template);
            let all_vars = template_ast::extract_all_variables(&nodes);
            let use_content = all_vars.iter().any(|v| v == "content");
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

        "json" => evaluate_structured_file(cwd, search, rule, component_name, "json"),

        "toml" => evaluate_structured_file(cwd, search, rule, component_name, "toml"),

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

            // Use AST-based interpolation for all templates
            let nodes = template_ast::parse_template(template);
            let title = template_ast::interpolate_ast(&nodes, &result.vars);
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
            if let Some(result) = evaluate_rule(config, component_rule, cwd, Some(component_name)) {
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
                    filename: None,
                        command: None,
                    timeout_ms: None,
                    env_name: None,
                    path: None,
                    paths: None,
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
                    search: Some("current".to_string()),
                    targets: Some(vec!["window".to_string(), "tab".to_string()]),
                    template: Some("SECOND".to_string()),
                    name: None,
                    filename: None,
                        command: None,
                    timeout_ms: None,
                    env_name: None,
                    path: None,
                    paths: None,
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

    #[test]
    fn test_compound_rule_with_paths_field() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json with name and version
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "my-app", "version": "1.2.3"}}"#).unwrap();

        // Create compound rule with paths field
        let mut components = HashMap::new();
        components.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None, // Inferred from filename
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("test-compound".to_string()),
                template: Some("{pkg.name} v{pkg.version}".to_string()),
                components: Some(components),
                require_all: Some(false),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Check that the compound rule matched
        assert_eq!(result.first_matched_rule, "test-compound");
        assert!(result.is_compound());
        assert_eq!(result.get_matched_components(), vec!["pkg"]);

        // Check that variables are properly namespaced
        assert_eq!(result.get_var("pkg.name").unwrap(), "my-app");
        assert_eq!(result.get_var("pkg.version").unwrap(), "1.2.3");

        // Check that the title was generated correctly
        let title = result.unified_title().unwrap();
        assert_eq!(title, "my-app v1.2.3");
    }

    #[test]
    fn test_compound_rule_with_paths_missing_field_fails() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json with only name (missing version)
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "my-app"}}"#).unwrap();

        // Create compound rule with paths field requiring both name and version
        let mut components = HashMap::new();
        components.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("test-compound".to_string()),
                template: Some("{pkg.name} v{pkg.version}".to_string()),
                components: Some(components),
                require_all: Some(false),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Should fall back to directory name since component failed
        assert_eq!(result.first_matched_rule, "fallback");
        assert!(!result.is_compound());
    }

    #[test]
    fn test_compound_rule_with_paths_require_all_true() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json with name and version
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "my-app", "version": "1.0.0", "author": "John Doe"}}"#).unwrap();

        // Create compound rule with two components, require_all = true
        let mut components = HashMap::new();
        components.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string(), "author".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("full-package-info".to_string()),
                template: Some("{pkg.name} v{pkg.version} by {pkg.author}".to_string()),
                components: Some(components),
                require_all: Some(true),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Check that the compound rule matched with all fields
        assert_eq!(result.first_matched_rule, "full-package-info");
        assert!(result.is_compound());

        // Check all three fields are present
        assert_eq!(result.get_var("pkg.name").unwrap(), "my-app");
        assert_eq!(result.get_var("pkg.version").unwrap(), "1.0.0");
        assert_eq!(result.get_var("pkg.author").unwrap(), "John Doe");

        let title = result.unified_title().unwrap();
        assert_eq!(title, "my-app v1.0.0 by John Doe");
    }

    #[test]
    fn test_compound_rule_with_advanced_template() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json with name and version
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "my-app", "version": "1.2.3"}}"#).unwrap();

        // Create compound rule with advanced template syntax (conditional segment)
        let mut components = HashMap::new();
        components.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("test-advanced".to_string()),
                // Using advanced template with conditional segment
                template: Some("{pkg.name}{ • v{pkg.version}}".to_string()),
                components: Some(components),
                require_all: Some(false),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Check that the compound rule matched
        assert_eq!(result.first_matched_rule, "test-advanced");
        assert!(result.is_compound());

        // Check that the title was generated with conditional segment
        let title = result.unified_title().unwrap();
        assert_eq!(title, "my-app • v1.2.3");
    }

    #[test]
    fn test_compound_rule_with_advanced_template_partial_match() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json with only name (missing version)
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "my-app"}}"#).unwrap();

        // Create compound rule with advanced template and require_all = false
        let mut components = HashMap::new();
        components.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                // Using paths but allowing partial match at component level
                paths: Some(vec!["name".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("test-partial".to_string()),
                // Conditional segment should hide when version is missing
                template: Some("{pkg.name}{ • v{pkg.version}}".to_string()),
                components: Some(components),
                require_all: Some(false),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Check that the compound rule matched
        assert_eq!(result.first_matched_rule, "test-partial");

        // Check that the conditional segment was hidden (version missing)
        let title = result.unified_title().unwrap();
        assert_eq!(title, "my-app");
    }

    #[test]
    fn test_compound_rule_with_fallback_values() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "api"}}"#).unwrap();

        // Create compound rule with fallback values (env var not set)
        let mut components = HashMap::new();
        components.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );
        components.insert(
            "env".to_string(),
            RuleConfig {
                rule_type: Some("env_var".to_string()),
                env_name: Some("NONEXISTENT_ENV".to_string()),
                search: None,
                filename: None,
                paths: None,
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("deployment-context".to_string()),
                // Fallback value for env (production) should be used
                template: Some("{pkg.name}{ • {env:production}}".to_string()),
                components: Some(components),
                require_all: Some(false),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Check that the compound rule matched
        assert_eq!(result.first_matched_rule, "deployment-context");

        // Check that fallback value was used for missing env var
        let title = result.unified_title().unwrap();
        assert_eq!(title, "api • production");
    }

    #[test]
    fn test_compound_rule_with_format_modifiers() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "my-very-long-package-name"}}"#).unwrap();

        // Create compound rule with format modifiers
        let mut components = HashMap::new();
        components.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("with-modifiers".to_string()),
                // Truncate modifier should limit to 15 chars
                template: Some("{pkg.name|truncate:15}".to_string()),
                components: Some(components),
                require_all: Some(false),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Check that the compound rule matched
        assert_eq!(result.first_matched_rule, "with-modifiers");

        // Check that truncate modifier was applied (uses Unicode ellipsis character)
        let title = result.unified_title().unwrap();
        assert_eq!(title, "my-very-long-p…");
    }

    #[test]
    fn test_compound_rule_with_icon_modifier() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json and a status file
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "api-server"}}"#).unwrap();

        let status_file = tmp.path().join("status.txt");
        let mut f = std::fs::File::create(&status_file).unwrap();
        writeln!(f, "healthy").unwrap();

        // Create compound rule with icon modifier
        let mut components = HashMap::new();
        components.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );
        components.insert(
            "health".to_string(),
            RuleConfig {
                rule_type: Some("shell_command".to_string()),
                command: Some("cat status.txt".to_string()),
                timeout_ms: Some(1000),
                search: None,
                filename: None,
                paths: None,
                template: None,
                targets: None,
                name: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("service-health".to_string()),
                // Icon modifier should map "healthy" to checkmark
                // Note: shell_command creates a "value" variable, so use health.value
                template: Some("{pkg.name}{ • {health.value|icon:healthy=✓,degraded=⚠,down=✗}}".to_string()),
                components: Some(components),
                require_all: Some(false),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Check that the compound rule matched
        assert_eq!(result.first_matched_rule, "service-health");

        // Check that icon modifier was applied
        let title = result.unified_title().unwrap();
        assert_eq!(title, "api-server • ✓");
    }

    #[test]
    fn test_compound_rule_with_multiple_conditional_segments() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create only a package.json (no git repo)
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "termtitle"}}"#).unwrap();

        // Create compound rule with multiple conditional segments
        let mut components = HashMap::new();
        components.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );
        components.insert(
            "git".to_string(),
            RuleConfig {
                rule_type: Some("git".to_string()),
                search: Some("up".to_string()),
                filename: None,
                paths: None,
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("full-context".to_string()),
                // Two conditional segments: git branch and language tag
                template: Some("{pkg.name}{ ({git.branch})}{ • Rust}".to_string()),
                components: Some(components),
                require_all: Some(false),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Check that the compound rule matched
        assert_eq!(result.first_matched_rule, "full-context");

        // Only pkg matched, so git branch segment should be hidden, but "Rust" has no variable dependency
        let title = result.unified_title().unwrap();
        // Note: The third segment " • Rust" is a literal with no variable, so it stays
        assert_eq!(title, "termtitle • Rust");
    }

    #[test]
    fn test_compound_rule_fallback_pattern() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json without author field
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "myapp", "version": "1.2.3"}}"#).unwrap();

        // Create two compound rules: first requires author, second doesn't
        let mut components1 = HashMap::new();
        components1.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string(), "author".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let mut components2 = HashMap::new();
        components2.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![
                RuleConfig {
                    rule_type: Some("compound".to_string()),
                    name: Some("package-with-author".to_string()),
                    template: Some("{pkg.name} v{pkg.version} by {pkg.author}".to_string()),
                    components: Some(components1),
                    require_all: Some(true),
                    search: None,
                    targets: None,
                    filename: None,
                        command: None,
                    timeout_ms: None,
                    env_name: None,
                    path: None,
                    paths: None,
                },
                RuleConfig {
                    rule_type: Some("compound".to_string()),
                    name: Some("package-basic".to_string()),
                    template: Some("{pkg.name} v{pkg.version}".to_string()),
                    components: Some(components2),
                    require_all: Some(true),
                    search: None,
                    targets: None,
                    filename: None,
                        command: None,
                    timeout_ms: None,
                    env_name: None,
                    path: None,
                    paths: None,
                },
            ],
        };

        let result = evaluate(&config, tmp.path());

        // First rule should fail (missing author), second should match
        assert_eq!(result.first_matched_rule, "package-basic");
        let title = result.unified_title().unwrap();
        assert_eq!(title, "myapp v1.2.3");
    }

    #[test]
    fn test_compound_rule_fallback_pattern_with_author() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json WITH author field
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "myapp", "version": "1.2.3", "author": "Tom"}}"#).unwrap();

        // Create two compound rules: first requires author, second doesn't
        let mut components1 = HashMap::new();
        components1.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string(), "author".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let mut components2 = HashMap::new();
        components2.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![
                RuleConfig {
                    rule_type: Some("compound".to_string()),
                    name: Some("package-with-author".to_string()),
                    template: Some("{pkg.name} v{pkg.version} by {pkg.author}".to_string()),
                    components: Some(components1),
                    require_all: Some(true),
                    search: None,
                    targets: None,
                    filename: None,
                        command: None,
                    timeout_ms: None,
                    env_name: None,
                    path: None,
                    paths: None,
                },
                RuleConfig {
                    rule_type: Some("compound".to_string()),
                    name: Some("package-basic".to_string()),
                    template: Some("{pkg.name} v{pkg.version}".to_string()),
                    components: Some(components2),
                    require_all: Some(true),
                    search: None,
                    targets: None,
                    filename: None,
                        command: None,
                    timeout_ms: None,
                    env_name: None,
                    path: None,
                    paths: None,
                },
            ],
        };

        let result = evaluate(&config, tmp.path());

        // First rule should match (has author)
        assert_eq!(result.first_matched_rule, "package-with-author");
        let title = result.unified_title().unwrap();
        assert_eq!(title, "myapp v1.2.3 by Tom");
    }

    #[test]
    fn test_compound_rule_mixed_matching_all_components() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create package.json with multiple fields
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "myapp", "version": "1.0.0"}}"#).unwrap();

        // Set env var
        std::env::set_var("TERMTITLE_TEST_NODE_ENV", "development");

        // Create compound rule with three components (pkg name, pkg version, env), require_all = false
        let mut components = HashMap::new();
        components.insert(
            "name".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );
        components.insert(
            "ver".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["version".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );
        components.insert(
            "env".to_string(),
            RuleConfig {
                rule_type: Some("env_var".to_string()),
                env_name: Some("TERMTITLE_TEST_NODE_ENV".to_string()),
                search: None,
                filename: None,
                paths: None,
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("project-context".to_string()),
                template: Some("{name.name}{ v{ver.version}}{ • {env.value}}".to_string()),
                components: Some(components),
                require_all: Some(false),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // All three components should match
        assert_eq!(result.first_matched_rule, "project-context");
        assert!(result.is_compound());
        let matched_components = result.get_matched_components();
        assert_eq!(matched_components.len(), 3);
        assert!(matched_components.contains(&"name".to_string()));
        assert!(matched_components.contains(&"ver".to_string()));
        assert!(matched_components.contains(&"env".to_string()));

        // Check title includes all three parts
        let title = result.unified_title().unwrap();
        assert_eq!(title, "myapp v1.0.0 • development");

        // Clean up env var
        std::env::remove_var("TERMTITLE_TEST_NODE_ENV");
    }

    #[test]
    fn test_compound_rule_mixed_matching_partial() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create ONLY package.json (no git, no env var)
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "myapp"}}"#).unwrap();

        // Create compound rule with three components, require_all = false
        let mut components = HashMap::new();
        components.insert(
            "pkg".to_string(),
            RuleConfig {
                rule_type: None,
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string()]),
                search: Some("current".to_string()),
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );
        components.insert(
            "git".to_string(),
            RuleConfig {
                rule_type: Some("git".to_string()),
                search: Some("current".to_string()),
                filename: None,
                paths: None,
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            },
        );
        components.insert(
            "env".to_string(),
            RuleConfig {
                rule_type: Some("env_var".to_string()),
                env_name: Some("NODE_ENV".to_string()),
                search: None,
                filename: None,
                paths: None,
                template: None,
                targets: None,
                name: None,
                command: None,
                timeout_ms: None,
                path: None,
                components: None,
                require_all: None,
            },
        );

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: Some("compound".to_string()),
                name: Some("project-context".to_string()),
                template: Some("{pkg.name}{ [{git.branch}]}{ • {env}}".to_string()),
                components: Some(components),
                require_all: Some(false),
                search: None,
                targets: None,
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Only pkg component should match
        assert_eq!(result.first_matched_rule, "project-context");
        assert!(result.is_compound());
        let matched_components = result.get_matched_components();
        assert_eq!(matched_components.len(), 1);
        assert_eq!(matched_components[0], "pkg");

        // Check title - conditional segments should be hidden
        let title = result.unified_title().unwrap();
        assert_eq!(title, "myapp");
    }

    // ============================================================================
    // Tests for non-compound rules with paths (flat paths mode)
    // ============================================================================

    #[test]
    fn test_non_compound_rule_with_paths_all_present() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json with all fields
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "my-app", "version": "1.2.3", "author": "John"}}"#).unwrap();

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: None, // Inferred from filename
                name: Some("pkg-with-author".to_string()),
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string(), "author".to_string()]),
                template: Some("{name} v{version} by {author}".to_string()),
                search: Some("current".to_string()),
                targets: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Should match the rule
        assert_eq!(result.first_matched_rule, "pkg-with-author");
        assert!(!result.is_compound()); // Not a compound rule

        // Variables should be flat (not namespaced)
        assert_eq!(result.get_var("name").unwrap(), "my-app");
        assert_eq!(result.get_var("version").unwrap(), "1.2.3");
        assert_eq!(result.get_var("author").unwrap(), "John");

        // Title should be generated correctly
        let title = result.unified_title().unwrap();
        assert_eq!(title, "my-app v1.2.3 by John");
    }

    #[test]
    fn test_non_compound_rule_with_paths_optional_missing() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json WITHOUT author
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "my-app", "version": "1.2.3"}}"#).unwrap();

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: None,
                name: Some("pkg-optional-author".to_string()),
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string(), "author".to_string()]),
                // author is inside conditional segment, so it's optional
                template: Some("{name} v{version}{ by {author}}".to_string()),
                search: Some("current".to_string()),
                targets: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Should match because name and version exist (author is optional)
        assert_eq!(result.first_matched_rule, "pkg-optional-author");

        // Title should have conditional segment hidden
        let title = result.unified_title().unwrap();
        assert_eq!(title, "my-app v1.2.3");
    }

    #[test]
    fn test_non_compound_rule_with_paths_required_missing_fails() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json WITHOUT name (required)
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"version": "1.2.3"}}"#).unwrap();

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: None,
                name: Some("pkg-rule".to_string()),
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string()]),
                // name is required (outside conditional)
                template: Some("{name}{ v{version}}".to_string()),
                search: Some("current".to_string()),
                targets: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        // Should fallback because name is required but missing
        assert_eq!(result.first_matched_rule, "fallback");
    }

    #[test]
    fn test_non_compound_rule_with_paths_fallback_chain() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json with name and version but NOT author
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "my-app", "version": "1.0.0"}}"#).unwrap();

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![
                // First rule: requires author (no conditional segment)
                RuleConfig {
                    rule_type: None,
                    name: Some("with-author".to_string()),
                    filename: Some("package.json".to_string()),
                    paths: Some(vec!["name".to_string(), "version".to_string(), "author".to_string()]),
                    template: Some("{name} v{version} by {author}".to_string()),
                    search: Some("current".to_string()),
                    targets: None,
                        command: None,
                    timeout_ms: None,
                    env_name: None,
                    path: None,
                    components: None,
                    require_all: None,
                },
                // Second rule: just name and version
                RuleConfig {
                    rule_type: None,
                    name: Some("basic".to_string()),
                    filename: Some("package.json".to_string()),
                    paths: Some(vec!["name".to_string(), "version".to_string()]),
                    template: Some("{name} v{version}".to_string()),
                    search: Some("current".to_string()),
                    targets: None,
                        command: None,
                    timeout_ms: None,
                    env_name: None,
                    path: None,
                    components: None,
                    require_all: None,
                },
            ],
        };

        let result = evaluate(&config, tmp.path());

        // First rule should fail (author missing), second should match
        assert_eq!(result.first_matched_rule, "basic");
        let title = result.unified_title().unwrap();
        assert_eq!(title, "my-app v1.0.0");
    }

    #[test]
    fn test_non_compound_rule_with_paths_toml() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a Cargo.toml
        let cargo_file = tmp.path().join("Cargo.toml");
        let mut f = std::fs::File::create(&cargo_file).unwrap();
        writeln!(f, "[package]\nname = \"my-crate\"\nversion = \"0.1.0\"").unwrap();

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: None, // Inferred from .toml extension
                name: Some("cargo-rule".to_string()),
                filename: Some("Cargo.toml".to_string()),
                paths: Some(vec!["package.name".to_string(), "package.version".to_string()]),
                template: Some("{package.name} v{package.version}".to_string()),
                search: Some("current".to_string()),
                targets: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        assert_eq!(result.first_matched_rule, "cargo-rule");
        assert_eq!(result.get_var("package.name").unwrap(), "my-crate");
        assert_eq!(result.get_var("package.version").unwrap(), "0.1.0");

        let title = result.unified_title().unwrap();
        assert_eq!(title, "my-crate v0.1.0");
    }

    #[test]
    fn test_non_compound_rule_paths_with_advanced_template() {
        use std::io::Write;

        let tmp = TempDir::new().unwrap();

        // Create a package.json with name and version
        let pkg_file = tmp.path().join("package.json");
        let mut f = std::fs::File::create(&pkg_file).unwrap();
        writeln!(f, r#"{{"name": "my-app", "version": "2.0.0"}}"#).unwrap();

        let config = Config {
            shell_timeout_ms: 500,
            fallback_title: "{dir}".to_string(),
            default_targets: vec!["both".to_string()],
            rules: vec![RuleConfig {
                rule_type: None,
                name: Some("advanced-template".to_string()),
                filename: Some("package.json".to_string()),
                paths: Some(vec!["name".to_string(), "version".to_string()]),
                // Uses advanced template with conditional segment
                template: Some("{name}{ • v{version}}".to_string()),
                search: Some("current".to_string()),
                targets: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                components: None,
                require_all: None,
            }],
        };

        let result = evaluate(&config, tmp.path());

        assert_eq!(result.first_matched_rule, "advanced-template");
        let title = result.unified_title().unwrap();
        assert_eq!(title, "my-app • v2.0.0");
    }
}
