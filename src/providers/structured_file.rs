//! Structured file provider - extracts values from JSON/TOML files using path expressions.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use super::path_expr;
use super::{dir_name, ProviderResult, Search, walk_dirs};
use crate::template::{extract_path_placeholders, vars_builder};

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
    pub fn from_str(s: &str) -> Option<Self> {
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

/// Evaluate with template-based path extraction.
///
/// Supports two modes:
/// - Legacy: If `path` is Some, extract single value to `{value}` and `{name}`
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
        .and_then(FileFormat::from_str)
        .or_else(|| FileFormat::from_filename(filename))?;

    // Check if template mode: template has path placeholders (dots in placeholders)
    let template_paths = template
        .map(extract_path_placeholders)
        .unwrap_or_default();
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
        assert!(result.vars.get("package.description").is_none());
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
}
