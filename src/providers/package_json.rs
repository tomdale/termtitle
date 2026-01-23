//! Package.json provider - extracts name from package.json files.

use std::fs;
use std::path::Path;

use super::{dir_name, ProviderResult, Scope, walk_dirs};
use crate::template::vars_builder;

/// Evaluate the package_json rule
pub fn evaluate(cwd: &Path, scope: Scope, field: Option<&str>) -> Option<ProviderResult> {
    let field = field.unwrap_or("name");
    let dirs = walk_dirs(cwd, scope);

    for dir in dirs {
        let package_path = dir.join("package.json");
        if package_path.exists() {
            if let Ok(content) = fs::read_to_string(&package_path) {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                    if let Some(value) = json.get(field).and_then(|v| v.as_str()) {
                        let dir_str = dir_name(&dir);
                        return Some(ProviderResult {
                            matched_dir: dir.to_string_lossy().to_string(),
                            vars: vars_builder().name(value).dir(&dir_str).build(),
                        });
                    }
                }
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn test_package_json_in_current() {
        let tmp = TempDir::new().unwrap();
        let package_path = tmp.path().join("package.json");
        let mut file = fs::File::create(&package_path).unwrap();
        writeln!(file, r#"{{"name": "test-project"}}"#).unwrap();

        let result = evaluate(tmp.path(), Scope::Current, None).unwrap();
        assert_eq!(result.vars.get("name").unwrap(), "test-project");
    }

    #[test]
    fn test_package_json_in_ancestor() {
        let tmp = TempDir::new().unwrap();
        let package_path = tmp.path().join("package.json");
        let mut file = fs::File::create(&package_path).unwrap();
        writeln!(file, r#"{{"name": "parent-project"}}"#).unwrap();

        let subdir = tmp.path().join("src");
        fs::create_dir(&subdir).unwrap();

        let result = evaluate(&subdir, Scope::Ancestors, None).unwrap();
        assert_eq!(result.vars.get("name").unwrap(), "parent-project");
    }

    #[test]
    fn test_no_package_json() {
        let tmp = TempDir::new().unwrap();
        let result = evaluate(tmp.path(), Scope::Current, None);
        assert!(result.is_none());
    }
}
