//! Cargo.toml provider - extracts name from Cargo.toml files.

use std::fs;
use std::path::Path;

use super::{dir_name, ProviderResult, Scope, walk_dirs};
use crate::template::vars_builder;

/// Evaluate the cargo_toml rule
pub fn evaluate(cwd: &Path, scope: Scope, field: Option<&str>) -> Option<ProviderResult> {
    let field = field.unwrap_or("name");
    let dirs = walk_dirs(cwd, scope);

    for dir in dirs {
        let cargo_path = dir.join("Cargo.toml");
        if cargo_path.exists() {
            if let Ok(content) = fs::read_to_string(&cargo_path) {
                if let Ok(toml) = content.parse::<toml::Table>() {
                    if let Some(package) = toml.get("package").and_then(|p| p.as_table()) {
                        if let Some(value) = package.get(field).and_then(|v| v.as_str()) {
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
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn test_cargo_toml_in_current() {
        let tmp = TempDir::new().unwrap();
        let cargo_path = tmp.path().join("Cargo.toml");
        let mut file = fs::File::create(&cargo_path).unwrap();
        writeln!(
            file,
            r#"[package]
name = "test-crate"
version = "0.1.0""#
        )
        .unwrap();

        let result = evaluate(tmp.path(), Scope::Current, None).unwrap();
        assert_eq!(result.vars.get("name").unwrap(), "test-crate");
    }

    #[test]
    fn test_cargo_toml_in_ancestor() {
        let tmp = TempDir::new().unwrap();
        let cargo_path = tmp.path().join("Cargo.toml");
        let mut file = fs::File::create(&cargo_path).unwrap();
        writeln!(
            file,
            r#"[package]
name = "parent-crate"
version = "0.1.0""#
        )
        .unwrap();

        let subdir = tmp.path().join("src");
        fs::create_dir(&subdir).unwrap();

        let result = evaluate(&subdir, Scope::Ancestors, None).unwrap();
        assert_eq!(result.vars.get("name").unwrap(), "parent-crate");
    }
}
