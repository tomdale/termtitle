//! Template string interpolation for title formatting.

use std::collections::HashMap;

/// Interpolate template variables in a string.
/// Variables are in the format `{name}`.
pub fn interpolate(template: &str, vars: &HashMap<String, String>) -> String {
    let mut result = template.to_string();

    for (key, value) in vars {
        let placeholder = format!("{{{}}}", key);
        result = result.replace(&placeholder, value);
    }

    result
}

/// Extract all placeholder names from a template string.
/// "{name} - {package.version}" -> ["name", "package.version"]
pub fn extract_placeholders(template: &str) -> Vec<String> {
    let mut placeholders = Vec::new();
    let mut chars = template.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '{' {
            let mut name = String::new();
            for c in chars.by_ref() {
                if c == '}' {
                    if !name.is_empty() {
                        placeholders.push(name);
                    }
                    break;
                }
                name.push(c);
            }
        }
    }

    placeholders
}

/// Extract placeholders that contain dots (path expressions).
/// "{name} - {package.version}" -> ["package.version"]
pub fn extract_path_placeholders(template: &str) -> Vec<String> {
    extract_placeholders(template)
        .into_iter()
        .filter(|p| p.contains('.'))
        .collect()
}

/// Create a variables map from common fields
pub fn vars_builder() -> VarsBuilder {
    VarsBuilder::new()
}

pub struct VarsBuilder {
    vars: HashMap<String, String>,
}

impl VarsBuilder {
    pub fn new() -> Self {
        Self {
            vars: HashMap::new(),
        }
    }

    pub fn dir(mut self, dir: &str) -> Self {
        self.vars.insert("dir".to_string(), dir.to_string());
        self
    }

    pub fn name(mut self, name: &str) -> Self {
        self.vars.insert("name".to_string(), name.to_string());
        self
    }

    pub fn repo(mut self, repo: &str) -> Self {
        self.vars.insert("repo".to_string(), repo.to_string());
        self
    }

    pub fn branch(mut self, branch: &str) -> Self {
        self.vars.insert("branch".to_string(), branch.to_string());
        self
    }

    pub fn value(mut self, value: &str) -> Self {
        self.vars.insert("value".to_string(), value.to_string());
        self
    }

    pub fn filename(mut self, filename: &str) -> Self {
        self.vars.insert("filename".to_string(), filename.to_string());
        self
    }

    pub fn content(mut self, content: &str) -> Self {
        self.vars.insert("content".to_string(), content.to_string());
        self
    }

    pub fn hostname(mut self, hostname: &str) -> Self {
        self.vars.insert("hostname".to_string(), hostname.to_string());
        self
    }

    pub fn build(self) -> HashMap<String, String> {
        self.vars
    }
}

impl Default for VarsBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_interpolation() {
        let vars = vars_builder().name("myproject").build();
        assert_eq!(interpolate("{name}", &vars), "myproject");
    }

    #[test]
    fn test_extract_placeholders_simple() {
        assert_eq!(extract_placeholders("{name}"), vec!["name"]);
    }

    #[test]
    fn test_extract_placeholders_multiple() {
        let placeholders = extract_placeholders("{name} - {version}");
        assert_eq!(placeholders, vec!["name", "version"]);
    }

    #[test]
    fn test_extract_placeholders_with_dots() {
        let placeholders = extract_placeholders("{package.name} v{package.version}");
        assert_eq!(placeholders, vec!["package.name", "package.version"]);
    }

    #[test]
    fn test_extract_placeholders_mixed() {
        let placeholders = extract_placeholders("{dir} - {package.name}");
        assert_eq!(placeholders, vec!["dir", "package.name"]);
    }

    #[test]
    fn test_extract_placeholders_empty() {
        assert!(extract_placeholders("no placeholders here").is_empty());
    }

    #[test]
    fn test_extract_placeholders_empty_braces() {
        // Empty braces {} should not produce a placeholder
        assert!(extract_placeholders("{}").is_empty());
    }

    #[test]
    fn test_extract_path_placeholders() {
        let paths = extract_path_placeholders("{dir} - {package.name} v{package.version}");
        assert_eq!(paths, vec!["package.name", "package.version"]);
    }

    #[test]
    fn test_extract_path_placeholders_none() {
        let paths = extract_path_placeholders("{dir} - {name}");
        assert!(paths.is_empty());
    }

    #[test]
    fn test_multiple_variables() {
        let vars = vars_builder()
            .repo("myrepo")
            .branch("main")
            .build();
        assert_eq!(interpolate("{repo}:{branch}", &vars), "myrepo:main");
    }

    #[test]
    fn test_missing_variable() {
        let vars = vars_builder().name("test").build();
        // Missing variables are left as-is
        assert_eq!(interpolate("{name} - {missing}", &vars), "test - {missing}");
    }

    #[test]
    fn test_no_variables() {
        let vars = HashMap::new();
        assert_eq!(interpolate("static title", &vars), "static title");
    }
}
