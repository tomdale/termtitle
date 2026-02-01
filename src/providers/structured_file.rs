//! Structured file provider - extracts values from JSON/TOML files using path expressions.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use super::path_expr;
use super::{dir_name, ProviderResult, Search, walk_dirs};
use crate::template::vars_builder;
use crate::template_ast::{extract_all_variables, extract_path_variables, extract_required_variables, parse_template};

/// Supported file formats
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    Json,
    Toml,
}

impl FileFormat {
    /// Infer format from filename extension
    pub fn from_filename(filename: &str) -> Option<Self> {
        let ext = filename.rsplit('.').next()?.to_lowercase();
        match ext.as_str() {
            "json" => Some(FileFormat::Json),
            "toml" => Some(FileFormat::Toml),
            _ => None,
        }
    }

    /// Parse format from string
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "json" => Some(FileFormat::Json),
            "toml" => Some(FileFormat::Toml),
            _ => None,
        }
    }
}

/// Evaluate the structured_file rule with legacy single-path mode.
///
/// # Arguments
/// * `cwd` - Current working directory
/// * `search` - Whether to search current directory only or walk up to ancestors
/// * `filename` - The filename to search for (e.g., "package.json")
/// * `format` - Optional explicit format ("json", "toml"); inferred from extension if not provided
/// * `path` - Dot-notation path expression (e.g., "name", "package.name")
pub fn evaluate(
    cwd: &Path,
    search: Search,
    filename: &str,
    format: Option<&str>,
    path: &str,
) -> Option<ProviderResult> {
    evaluate_with_template(cwd, search, filename, format, Some(path), None)
}

/// Evaluate with component name and paths for file accessor mode.
///
/// # Arguments
/// * `cwd` - Current working directory
/// * `search` - Whether to search current directory only or walk up to ancestors
/// * `filename` - The filename to search for (e.g., "package.json")
/// * `format` - Optional explicit format ("json", "toml"); inferred from extension if not provided
/// * `component_name` - Component name for namespacing keys
/// * `paths` - List of path expressions to extract (ALL must exist with non-empty values)
pub fn evaluate_with_paths(
    cwd: &Path,
    search: Search,
    filename: &str,
    format: Option<&str>,
    component_name: &str,
    paths: &[String],
) -> Option<ProviderResult> {
    // Determine format: explicit > inferred from extension
    let file_format = format
        .and_then(FileFormat::parse)
        .or_else(|| FileFormat::from_filename(filename))?;

    let dirs = walk_dirs(cwd, search);

    for dir in dirs {
        let file_path = dir.join(filename);
        if !file_path.exists() {
            continue;
        }

        let content = fs::read_to_string(&file_path).ok()?;

        // Use file accessor mode
        let accessor_vars = evaluate_file_accessor(component_name, paths, file_format, &content)?;

        // Build vars with standard fields plus namespaced accessor vars
        let dir_str = dir_name(&dir);
        let mut vars = vars_builder().filename(filename).dir(&dir_str).build();
        vars.extend(accessor_vars);

        return Some(ProviderResult {
            matched_dir: dir.to_string_lossy().to_string(),
            vars,
        });
    }

    None
}

/// Evaluate with multiple paths for non-compound rules (flat paths mode).
///
/// This mode extracts paths specified in the `paths` field and makes them available
/// as template variables with the path expression as the key:
/// - `paths = ["name", "version"]` → `{name}`, `{version}`
/// - `paths = ["package.name"]` → `{package.name}`
///
/// The semantics are template-aware:
/// - Variables outside conditional segments are REQUIRED - rule fails if missing
/// - Variables inside conditional segments are OPTIONAL - missing ones cause segment to hide
///
/// # Arguments
/// * `cwd` - Current working directory
/// * `search` - Whether to search current directory only or walk up to ancestors
/// * `filename` - The filename to search for (e.g., "package.json")
/// * `format` - Optional explicit format ("json", "toml"); inferred from extension if not provided
/// * `paths` - List of path expressions to extract
/// * `template` - Optional template string to determine required vs optional paths
pub fn evaluate_with_flat_paths(
    cwd: &Path,
    search: Search,
    filename: &str,
    format: Option<&str>,
    paths: &[String],
    template: Option<&str>,
) -> Option<ProviderResult> {
    // Determine format: explicit > inferred from extension
    let file_format = format
        .and_then(FileFormat::parse)
        .or_else(|| FileFormat::from_filename(filename))?;

    // Parse template to determine which paths are required vs optional
    let (required_vars, all_template_vars) = if let Some(tmpl) = template {
        let nodes = parse_template(tmpl);
        (extract_required_variables(&nodes), extract_all_variables(&nodes))
    } else {
        // No template: all paths are required
        (paths.to_vec(), paths.to_vec())
    };

    let dirs = walk_dirs(cwd, search);

    for dir in dirs {
        let file_path = dir.join(filename);
        if !file_path.exists() {
            continue;
        }

        let content = fs::read_to_string(&file_path).ok()?;

        // Extract all paths that are either in the paths list or referenced in template
        let paths_to_extract: Vec<String> = paths.iter()
            .chain(all_template_vars.iter())
            .filter(|p| !p.is_empty())
            .cloned()
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();

        // Extract values with template-aware semantics
        if let Some(extracted) = evaluate_flat_paths(&paths_to_extract, &required_vars, file_format, &content) {
            // Build vars with standard fields plus extracted paths
            let dir_str = dir_name(&dir);
            let mut vars = vars_builder().filename(filename).dir(&dir_str).build();
            vars.extend(extracted);

            return Some(ProviderResult {
                matched_dir: dir.to_string_lossy().to_string(),
                vars,
            });
        }
    }

    None
}

/// Extract multiple paths without namespacing - path expression becomes the key.
///
/// Template-aware semantics:
/// - Required paths (outside conditional segments) MUST exist with non-empty values
/// - Optional paths (inside conditional segments) are extracted if present but don't cause failure
///
/// # Arguments
/// * `paths` - All path expressions to extract
/// * `required_paths` - Path expressions that MUST exist (outside conditional segments)
/// * `file_format` - The file format (Json or Toml)
/// * `content` - The file content as a string
///
/// # Returns
/// * `Some(HashMap)` with keys being path expressions if all required paths exist
/// * `None` if any required path is missing or has an empty value
fn evaluate_flat_paths(
    paths: &[String],
    required_paths: &[String],
    file_format: FileFormat,
    content: &str,
) -> Option<HashMap<String, String>> {
    let mut vars = HashMap::new();

    for path in paths {
        let value = match file_format {
            FileFormat::Json => {
                let json: serde_json::Value = serde_json::from_str(content).ok()?;
                path_expr::extract_json(&json, path)
            }
            FileFormat::Toml => {
                let toml: toml::Value = content.parse().ok()?;
                path_expr::extract_toml(&toml, path)
            }
        };

        match value {
            Some(v) if !v.is_empty() => {
                vars.insert(path.clone(), v);
            }
            _ => {
                // Path is missing or empty - check if it's required
                if required_paths.contains(path) {
                    return None;
                }
                // Optional path - continue without adding to vars
            }
        }
    }

    // Double-check that all required paths were found
    for required in required_paths {
        if !vars.contains_key(required) {
            return None;
        }
    }

    Some(vars)
}

/// Evaluate file accessor mode - extract multiple paths with namespaced keys.
///
/// This mode is used when the `paths` field is present in the config.
/// ALL specified paths must exist with non-empty values for the function to succeed.
///
/// # Arguments
/// * `component_name` - Name of the component (for namespacing keys as "component.path")
/// * `paths` - List of path expressions to extract
/// * `file_format` - The file format (Json or Toml)
/// * `content` - The file content as a string
///
/// # Returns
/// * `Some(HashMap)` with keys like "component.path" if ALL paths exist with non-empty values
/// * `None` if any path is missing or has an empty value
pub fn evaluate_file_accessor(
    component_name: &str,
    paths: &[String],
    file_format: FileFormat,
    content: &str,
) -> Option<HashMap<String, String>> {
    let mut vars = HashMap::new();

    for path in paths {
        let value = match file_format {
            FileFormat::Json => {
                let json: serde_json::Value = serde_json::from_str(content).ok()?;
                path_expr::extract_json(&json, path)?
            }
            FileFormat::Toml => {
                let toml: toml::Value = content.parse().ok()?;
                path_expr::extract_toml(&toml, path)?
            }
        };

        // Empty value means component fails
        if value.is_empty() {
            return None;
        }

        // Namespace the key as "component.path"
        let key = format!("{}.{}", component_name, path);
        vars.insert(key, value);
    }

    // All paths extracted successfully with non-empty values
    Some(vars)
}

/// Evaluate with template-based path extraction.
///
/// Supports three modes:
/// - File Accessor: If `paths` (plural) is Some, extract all specified paths with namespaced keys
/// - Legacy: If `path` (singular) is Some, extract single value to `{value}` and `{name}`
/// - Template: If `template` has path placeholders (e.g., `{package.name}`),
///   extract all paths from template and make them available as template vars
///
/// # Arguments
/// * `cwd` - Current working directory
/// * `search` - Whether to search current directory only or walk up to ancestors
/// * `filename` - The filename to search for (e.g., "package.json")
/// * `format` - Optional explicit format ("json", "toml"); inferred from extension if not provided
/// * `path` - Optional legacy single path expression
/// * `template` - Optional template string; if it contains path placeholders, use template mode
pub fn evaluate_with_template(
    cwd: &Path,
    search: Search,
    filename: &str,
    format: Option<&str>,
    path: Option<&str>,
    template: Option<&str>,
) -> Option<ProviderResult> {
    // Determine format: explicit > inferred from extension
    let file_format = format
        .and_then(FileFormat::parse)
        .or_else(|| FileFormat::from_filename(filename))?;

    // Check if template mode: template has path placeholders (dots in placeholders)
    let template_paths = template.map(|t| {
        let nodes = parse_template(t);
        extract_path_variables(&nodes)
    }).unwrap_or_default();
    let use_template_mode = !template_paths.is_empty();

    let dirs = walk_dirs(cwd, search);

    for dir in dirs {
        let file_path = dir.join(filename);
        if !file_path.exists() {
            continue;
        }

        let content = fs::read_to_string(&file_path).ok()?;
        let dir_str = dir_name(&dir);

        // Build vars depending on mode
        let vars = if use_template_mode {
            // Template mode: extract all paths from template
            let path_strs: Vec<&str> = template_paths.iter().map(|s| s.as_str()).collect();

            let extracted: HashMap<String, String> = match file_format {
                FileFormat::Json => {
                    let json: serde_json::Value = serde_json::from_str(&content).ok()?;
                    path_expr::extract_json_multi(&json, &path_strs)
                }
                FileFormat::Toml => {
                    let toml: toml::Value = content.parse().ok()?;
                    path_expr::extract_toml_multi(&toml, &path_strs)
                }
            };

            // Rule fails if no paths could be extracted
            if extracted.is_empty() {
                continue;
            }

            // Build vars with standard fields plus extracted paths
            let mut vars = vars_builder().filename(filename).dir(&dir_str).build();
            for (k, v) in extracted {
                vars.insert(k, v);
            }
            vars
        } else {
            // Legacy mode: extract single path to {value} and {name}
            let single_path = path.unwrap_or("name");

            let extracted_value = match file_format {
                FileFormat::Json => {
                    let json: serde_json::Value = serde_json::from_str(&content).ok()?;
                    path_expr::extract_json(&json, single_path)?
                }
                FileFormat::Toml => {
                    let toml: toml::Value = content.parse().ok()?;
                    path_expr::extract_toml(&toml, single_path)?
                }
            };

            vars_builder()
                .value(&extracted_value)
                .name(&extracted_value) // Backwards compat alias
                .filename(filename)
                .dir(&dir_str)
                .build()
        };

        return Some(ProviderResult {
            matched_dir: dir.to_string_lossy().to_string(),
            vars,
        });
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn test_json_simple_path() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"name": "my-project"}}"#).unwrap();

        let result = evaluate(tmp.path(), Search::Current, "package.json", None, "name").unwrap();
        assert_eq!(result.vars.get("value").unwrap(), "my-project");
        assert_eq!(result.vars.get("name").unwrap(), "my-project");
    }

    #[test]
    fn test_json_nested_path() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("config.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"app": {{"name": "nested-app"}}}}"#).unwrap();

        let result =
            evaluate(tmp.path(), Search::Current, "config.json", None, "app.name").unwrap();
        assert_eq!(result.vars.get("value").unwrap(), "nested-app");
    }

    #[test]
    fn test_toml_nested_path() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("Cargo.toml");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, "[package]\nname = \"test-crate\"").unwrap();

        let result =
            evaluate(tmp.path(), Search::Current, "Cargo.toml", None, "package.name").unwrap();
        assert_eq!(result.vars.get("value").unwrap(), "test-crate");
    }

    #[test]
    fn test_explicit_format_override() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join(".projectrc"); // No extension
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"name": "rc-project"}}"#).unwrap();

        let result =
            evaluate(tmp.path(), Search::Current, ".projectrc", Some("json"), "name").unwrap();
        assert_eq!(result.vars.get("value").unwrap(), "rc-project");
    }

    #[test]
    fn test_array_index_access() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("data.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"items": ["first", "second"]}}"#).unwrap();

        let result =
            evaluate(tmp.path(), Search::Current, "data.json", None, "items.0").unwrap();
        assert_eq!(result.vars.get("value").unwrap(), "first");
    }

    #[test]
    fn test_missing_path_returns_none() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"name": "test"}}"#).unwrap();

        let result = evaluate(
            tmp.path(),
            Search::Current,
            "package.json",
            None,
            "nonexistent.path",
        );
        assert!(result.is_none());
    }

    #[test]
    fn test_unknown_format_returns_none() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("data.xml");
        fs::File::create(&file).unwrap();

        let result = evaluate(tmp.path(), Search::Current, "data.xml", None, "name");
        assert!(result.is_none());
    }

    #[test]
    fn test_search_up() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"name": "parent-project"}}"#).unwrap();

        let subdir = tmp.path().join("src");
        fs::create_dir(&subdir).unwrap();

        let result = evaluate(&subdir, Search::Up, "package.json", None, "name").unwrap();
        assert_eq!(result.vars.get("value").unwrap(), "parent-project");
    }

    #[test]
    fn test_search_parent_skips_current() {
        let tmp = TempDir::new().unwrap();

        // Create parent package.json
        let parent_file = tmp.path().join("package.json");
        let mut f = fs::File::create(&parent_file).unwrap();
        writeln!(f, r#"{{"name": "workspace"}}"#).unwrap();

        // Create child dir with its own package.json
        let child = tmp.path().join("packages").join("app");
        fs::create_dir_all(&child).unwrap();
        let child_file = child.join("package.json");
        let mut f = fs::File::create(&child_file).unwrap();
        writeln!(f, r#"{{"name": "app"}}"#).unwrap();

        // Search::Parent from child should find parent's package.json, not child's
        let result = evaluate(&child, Search::Parent, "package.json", None, "name").unwrap();
        assert_eq!(result.vars.get("value").unwrap(), "workspace");
    }

    #[test]
    fn test_search_parent_no_match_in_parent() {
        let tmp = TempDir::new().unwrap();

        // Create child dir with package.json but no parent file
        let child = tmp.path().join("child");
        fs::create_dir_all(&child).unwrap();
        let child_file = child.join("package.json");
        let mut f = fs::File::create(&child_file).unwrap();
        writeln!(f, r#"{{"name": "child-only"}}"#).unwrap();

        // Search::Parent should not find anything (parent has no package.json)
        let result = evaluate(&child, Search::Parent, "package.json", None, "name");
        assert!(result.is_none());
    }

    #[test]
    fn test_pyproject_toml() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("pyproject.toml");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, "[project]\nname = \"my-python-project\"").unwrap();

        let result =
            evaluate(tmp.path(), Search::Current, "pyproject.toml", None, "project.name").unwrap();
        assert_eq!(result.vars.get("value").unwrap(), "my-python-project");
    }

    // Tests for template mode

    #[test]
    fn test_template_mode_extracts_multiple_paths() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("Cargo.toml");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, "[package]\nname = \"my-crate\"\nversion = \"1.2.3\"").unwrap();

        let result = evaluate_with_template(
            tmp.path(),
            Search::Current,
            "Cargo.toml",
            None,
            None,
            Some("{package.name} v{package.version}"),
        )
        .unwrap();

        // Template mode should extract path vars directly
        assert_eq!(result.vars.get("package.name").unwrap(), "my-crate");
        assert_eq!(result.vars.get("package.version").unwrap(), "1.2.3");

        // Standard vars should still be present
        assert!(result.vars.contains_key("dir"));
        assert!(result.vars.contains_key("filename"));
    }

    #[test]
    fn test_template_mode_json() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(
            f,
            r#"{{"name": "my-app", "version": "2.0.0", "repository": {{"url": "git://example.com"}}}}"#
        )
        .unwrap();

        let result = evaluate_with_template(
            tmp.path(),
            Search::Current,
            "package.json",
            None,
            None,
            Some("{name} ({repository.url})"),
        )
        .unwrap();

        // Non-path placeholder "name" is not extracted (no dot)
        // Only path placeholders are extracted
        assert_eq!(result.vars.get("repository.url").unwrap(), "git://example.com");
        // {name} without dot is not a path placeholder, won't be extracted in template mode
    }

    #[test]
    fn test_template_mode_partial_extraction_succeeds() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("Cargo.toml");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, "[package]\nname = \"my-crate\"").unwrap();

        // Template references package.name (exists) and package.description (missing)
        let result = evaluate_with_template(
            tmp.path(),
            Search::Current,
            "Cargo.toml",
            None,
            None,
            Some("{package.name}: {package.description}"),
        )
        .unwrap();

        // Should succeed with partial extraction
        assert_eq!(result.vars.get("package.name").unwrap(), "my-crate");
        // Missing path is not in vars
        assert!(!result.vars.contains_key("package.description"));
    }

    #[test]
    fn test_template_mode_all_paths_fail_returns_none() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("Cargo.toml");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, "[package]\nname = \"my-crate\"").unwrap();

        // Template references only paths that don't exist
        let result = evaluate_with_template(
            tmp.path(),
            Search::Current,
            "Cargo.toml",
            None,
            None,
            Some("{missing.path} {another.missing}"),
        );

        // Rule should fail
        assert!(result.is_none());
    }

    #[test]
    fn test_legacy_mode_still_works() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("Cargo.toml");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, "[package]\nname = \"legacy-crate\"").unwrap();

        // Using path parameter without template (legacy mode)
        let result = evaluate_with_template(
            tmp.path(),
            Search::Current,
            "Cargo.toml",
            None,
            Some("package.name"),
            None,
        )
        .unwrap();

        // Legacy mode puts value in {value} and {name}
        assert_eq!(result.vars.get("value").unwrap(), "legacy-crate");
        assert_eq!(result.vars.get("name").unwrap(), "legacy-crate");
    }

    #[test]
    fn test_template_without_path_placeholders_uses_legacy_mode() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("Cargo.toml");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, "[package]\nname = \"my-crate\"").unwrap();

        // Template without dots in placeholders -> legacy mode
        let result = evaluate_with_template(
            tmp.path(),
            Search::Current,
            "Cargo.toml",
            None,
            Some("package.name"),
            Some("{value} in {dir}"),
        )
        .unwrap();

        // Should use legacy mode since template has no path placeholders
        assert_eq!(result.vars.get("value").unwrap(), "my-crate");
    }

    #[test]
    fn test_template_mode_with_mixed_placeholders() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("Cargo.toml");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, "[package]\nname = \"mixed-crate\"\nversion = \"0.1.0\"").unwrap();

        // Template with both path placeholders and regular placeholders
        let result = evaluate_with_template(
            tmp.path(),
            Search::Current,
            "Cargo.toml",
            None,
            None,
            Some("{package.name} v{package.version} in {dir}"),
        )
        .unwrap();

        // Path placeholders extracted
        assert_eq!(result.vars.get("package.name").unwrap(), "mixed-crate");
        assert_eq!(result.vars.get("package.version").unwrap(), "0.1.0");
        // Standard vars available
        assert!(result.vars.contains_key("dir"));
    }

    // Tests for file accessor mode

    #[test]
    fn test_file_accessor_json_all_paths_exist() {
        let content = r#"{"name": "my-app", "version": "1.0.0"}"#;
        let paths = vec!["name".to_string(), "version".to_string()];

        let result = evaluate_file_accessor("pkg", &paths, FileFormat::Json, content).unwrap();

        assert_eq!(result.len(), 2);
        assert_eq!(result.get("pkg.name").unwrap(), "my-app");
        assert_eq!(result.get("pkg.version").unwrap(), "1.0.0");
    }

    #[test]
    fn test_file_accessor_toml_all_paths_exist() {
        let content = "[package]\nname = \"my-crate\"\nversion = \"2.0.0\"";
        let paths = vec!["package.name".to_string(), "package.version".to_string()];

        let result = evaluate_file_accessor("pkg", &paths, FileFormat::Toml, content).unwrap();

        assert_eq!(result.len(), 2);
        assert_eq!(result.get("pkg.package.name").unwrap(), "my-crate");
        assert_eq!(result.get("pkg.package.version").unwrap(), "2.0.0");
    }

    #[test]
    fn test_file_accessor_missing_path_returns_none() {
        let content = r#"{"name": "my-app"}"#;
        let paths = vec!["name".to_string(), "version".to_string()];

        let result = evaluate_file_accessor("pkg", &paths, FileFormat::Json, content);

        // Should return None because "version" is missing
        assert!(result.is_none());
    }

    #[test]
    fn test_file_accessor_empty_value_returns_none() {
        let content = r#"{"name": "my-app", "version": ""}"#;
        let paths = vec!["name".to_string(), "version".to_string()];

        let result = evaluate_file_accessor("pkg", &paths, FileFormat::Json, content);

        // Should return None because "version" is empty
        assert!(result.is_none());
    }

    #[test]
    fn test_file_accessor_single_path() {
        let content = r#"{"name": "single-app"}"#;
        let paths = vec!["name".to_string()];

        let result = evaluate_file_accessor("pkg", &paths, FileFormat::Json, content).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result.get("pkg.name").unwrap(), "single-app");
    }

    #[test]
    fn test_file_accessor_nested_paths() {
        let content = r#"{"package": {"name": "nested", "metadata": {"author": "John"}}}"#;
        let paths = vec!["package.name".to_string(), "package.metadata.author".to_string()];

        let result = evaluate_file_accessor("pkg", &paths, FileFormat::Json, content).unwrap();

        assert_eq!(result.len(), 2);
        assert_eq!(result.get("pkg.package.name").unwrap(), "nested");
        assert_eq!(result.get("pkg.package.metadata.author").unwrap(), "John");
    }

    #[test]
    fn test_evaluate_with_paths_success() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"name": "test-pkg", "version": "3.0.0"}}"#).unwrap();

        let paths = vec!["name".to_string(), "version".to_string()];
        let result = evaluate_with_paths(
            tmp.path(),
            Search::Current,
            "package.json",
            None,
            "pkg",
            &paths,
        )
        .unwrap();

        // Check namespaced keys
        assert_eq!(result.vars.get("pkg.name").unwrap(), "test-pkg");
        assert_eq!(result.vars.get("pkg.version").unwrap(), "3.0.0");
        // Standard vars should also be present
        assert!(result.vars.contains_key("dir"));
        assert!(result.vars.contains_key("filename"));
    }

    #[test]
    fn test_evaluate_with_paths_partial_fail() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"name": "test-pkg"}}"#).unwrap();

        let paths = vec!["name".to_string(), "version".to_string()];
        let result = evaluate_with_paths(
            tmp.path(),
            Search::Current,
            "package.json",
            None,
            "pkg",
            &paths,
        );

        // Should fail because version is missing
        assert!(result.is_none());
    }

    #[test]
    fn test_evaluate_with_paths_toml() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("Cargo.toml");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, "[package]\nname = \"test-crate\"\nversion = \"1.2.3\"").unwrap();

        let paths = vec!["package.name".to_string(), "package.version".to_string()];
        let result = evaluate_with_paths(
            tmp.path(),
            Search::Current,
            "Cargo.toml",
            None,
            "cargo",
            &paths,
        )
        .unwrap();

        assert_eq!(result.vars.get("cargo.package.name").unwrap(), "test-crate");
        assert_eq!(result.vars.get("cargo.package.version").unwrap(), "1.2.3");
    }

    // Tests for flat paths mode (non-compound rules with paths)

    #[test]
    fn test_flat_paths_all_required_present() {
        let content = r#"{"name": "my-app", "version": "1.0.0"}"#;
        let paths = vec!["name".to_string(), "version".to_string()];
        // All paths are required (no template)
        let required = paths.clone();

        let result = evaluate_flat_paths(&paths, &required, FileFormat::Json, content).unwrap();

        assert_eq!(result.len(), 2);
        assert_eq!(result.get("name").unwrap(), "my-app");
        assert_eq!(result.get("version").unwrap(), "1.0.0");
    }

    #[test]
    fn test_flat_paths_required_missing_fails() {
        let content = r#"{"name": "my-app"}"#;
        let paths = vec!["name".to_string(), "version".to_string()];
        // Both are required
        let required = paths.clone();

        let result = evaluate_flat_paths(&paths, &required, FileFormat::Json, content);

        // Should fail because "version" is required but missing
        assert!(result.is_none());
    }

    #[test]
    fn test_flat_paths_optional_missing_succeeds() {
        let content = r#"{"name": "my-app"}"#;
        let paths = vec!["name".to_string(), "version".to_string()];
        // Only "name" is required, "version" is optional
        let required = vec!["name".to_string()];

        let result = evaluate_flat_paths(&paths, &required, FileFormat::Json, content).unwrap();

        // Should succeed with only "name"
        assert_eq!(result.len(), 1);
        assert_eq!(result.get("name").unwrap(), "my-app");
        assert!(!result.contains_key("version"));
    }

    #[test]
    fn test_flat_paths_nested_paths() {
        let content = "[package]\nname = \"my-crate\"\nversion = \"1.2.3\"";
        let paths = vec!["package.name".to_string(), "package.version".to_string()];
        let required = paths.clone();

        let result = evaluate_flat_paths(&paths, &required, FileFormat::Toml, content).unwrap();

        assert_eq!(result.len(), 2);
        assert_eq!(result.get("package.name").unwrap(), "my-crate");
        assert_eq!(result.get("package.version").unwrap(), "1.2.3");
    }

    #[test]
    fn test_flat_paths_empty_value_fails_if_required() {
        let content = r#"{"name": "my-app", "version": ""}"#;
        let paths = vec!["name".to_string(), "version".to_string()];
        let required = paths.clone();

        let result = evaluate_flat_paths(&paths, &required, FileFormat::Json, content);

        // Should fail because "version" is empty
        assert!(result.is_none());
    }

    #[test]
    fn test_flat_paths_empty_value_ok_if_optional() {
        let content = r#"{"name": "my-app", "version": ""}"#;
        let paths = vec!["name".to_string(), "version".to_string()];
        // Only "name" is required
        let required = vec!["name".to_string()];

        let result = evaluate_flat_paths(&paths, &required, FileFormat::Json, content).unwrap();

        // Should succeed with only "name" (version is empty so not included)
        assert_eq!(result.len(), 1);
        assert_eq!(result.get("name").unwrap(), "my-app");
    }

    #[test]
    fn test_evaluate_with_flat_paths_all_required() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"name": "test-app", "version": "2.0.0"}}"#).unwrap();

        let paths = vec!["name".to_string(), "version".to_string()];
        // Template makes both required (no conditional segments)
        let result = evaluate_with_flat_paths(
            tmp.path(),
            Search::Current,
            "package.json",
            None,
            &paths,
            Some("{name} v{version}"),
        )
        .unwrap();

        // Keys should be the path expressions themselves
        assert_eq!(result.vars.get("name").unwrap(), "test-app");
        assert_eq!(result.vars.get("version").unwrap(), "2.0.0");
        // Standard vars should also be present
        assert!(result.vars.contains_key("dir"));
        assert!(result.vars.contains_key("filename"));
    }

    #[test]
    fn test_evaluate_with_flat_paths_optional_in_conditional() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        // Only has "name", missing "version"
        writeln!(f, r#"{{"name": "test-app"}}"#).unwrap();

        let paths = vec!["name".to_string(), "version".to_string()];
        // Template: {name} is required, {version} is optional (inside conditional)
        let result = evaluate_with_flat_paths(
            tmp.path(),
            Search::Current,
            "package.json",
            None,
            &paths,
            Some("{name}{ v{version}}"),
        )
        .unwrap();

        // Should succeed with only "name"
        assert_eq!(result.vars.get("name").unwrap(), "test-app");
        // version not present in vars
        assert!(!result.vars.contains_key("version"));
    }

    #[test]
    fn test_evaluate_with_flat_paths_required_missing_fails() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        // Missing "name" which is required
        writeln!(f, r#"{{"version": "1.0.0"}}"#).unwrap();

        let paths = vec!["name".to_string(), "version".to_string()];
        // Template: {name} is required (outside conditional)
        let result = evaluate_with_flat_paths(
            tmp.path(),
            Search::Current,
            "package.json",
            None,
            &paths,
            Some("{name}{ v{version}}"),
        );

        // Should fail because "name" is required but missing
        assert!(result.is_none());
    }

    #[test]
    fn test_evaluate_with_flat_paths_no_template() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"name": "test-app", "version": "1.0.0"}}"#).unwrap();

        let paths = vec!["name".to_string(), "version".to_string()];
        // No template means all paths are required
        let result = evaluate_with_flat_paths(
            tmp.path(),
            Search::Current,
            "package.json",
            None,
            &paths,
            None,
        )
        .unwrap();

        assert_eq!(result.vars.get("name").unwrap(), "test-app");
        assert_eq!(result.vars.get("version").unwrap(), "1.0.0");
    }

    #[test]
    fn test_evaluate_with_flat_paths_no_template_missing_fails() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, r#"{{"name": "test-app"}}"#).unwrap();

        let paths = vec!["name".to_string(), "version".to_string()];
        // No template means all paths are required
        let result = evaluate_with_flat_paths(
            tmp.path(),
            Search::Current,
            "package.json",
            None,
            &paths,
            None,
        );

        // Should fail because "version" is required but missing
        assert!(result.is_none());
    }

    #[test]
    fn test_evaluate_with_flat_paths_toml() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("Cargo.toml");
        let mut f = fs::File::create(&file).unwrap();
        writeln!(f, "[package]\nname = \"my-crate\"\nversion = \"1.2.3\"").unwrap();

        let paths = vec!["package.name".to_string(), "package.version".to_string()];
        let result = evaluate_with_flat_paths(
            tmp.path(),
            Search::Current,
            "Cargo.toml",
            None,
            &paths,
            Some("{package.name}{ v{package.version}}"),
        )
        .unwrap();

        assert_eq!(result.vars.get("package.name").unwrap(), "my-crate");
        assert_eq!(result.vars.get("package.version").unwrap(), "1.2.3");
    }

    #[test]
    fn test_evaluate_with_flat_paths_complex_template() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("package.json");
        let mut f = fs::File::create(&file).unwrap();
        // Has name and version but not author
        writeln!(f, r#"{{"name": "myapp", "version": "1.0.0"}}"#).unwrap();

        let paths = vec!["name".to_string(), "version".to_string(), "author".to_string()];
        // {name} required, {version} and {author} optional
        let result = evaluate_with_flat_paths(
            tmp.path(),
            Search::Current,
            "package.json",
            None,
            &paths,
            Some("{name}{ v{version}}{ by {author}}"),
        )
        .unwrap();

        assert_eq!(result.vars.get("name").unwrap(), "myapp");
        assert_eq!(result.vars.get("version").unwrap(), "1.0.0");
        // author not present
        assert!(!result.vars.contains_key("author"));
    }
}
