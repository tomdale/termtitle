//! File exists provider - checks for presence of a file.

use std::fs;
use std::path::Path;

use super::{dir_name, ProviderResult, Search, walk_dirs};
use crate::template::vars_builder;

/// Evaluate the file_exists rule
pub fn evaluate(
    cwd: &Path,
    search: Search,
    filename: &str,
    use_content: bool,
) -> Option<ProviderResult> {
    let dirs = walk_dirs(cwd, search);

    for dir in dirs {
        let file_path = dir.join(filename);
        if file_path.exists() && file_path.is_file() {
            let dir_str = dir_name(&dir);
            let mut builder = vars_builder()
                .filename(filename)
                .dir(&dir_str);

            if use_content {
                if let Ok(content) = fs::read_to_string(&file_path) {
                    let first_line = content.lines().next().unwrap_or("").trim();
                    builder = builder.content(first_line);
                }
            }

            return Some(ProviderResult {
                matched_dir: dir.to_string_lossy().to_string(),
                vars: builder.build(),
            });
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
    fn test_file_exists() {
        let tmp = TempDir::new().unwrap();
        let file_path = tmp.path().join("Makefile");
        fs::File::create(&file_path).unwrap();

        let result = evaluate(tmp.path(), Search::Current, "Makefile", false).unwrap();
        assert_eq!(result.vars.get("filename").unwrap(), "Makefile");
    }

    #[test]
    fn test_file_with_content() {
        let tmp = TempDir::new().unwrap();
        let file_path = tmp.path().join("VERSION");
        let mut file = fs::File::create(&file_path).unwrap();
        writeln!(file, "1.2.3").unwrap();

        let result = evaluate(tmp.path(), Search::Current, "VERSION", true).unwrap();
        assert_eq!(result.vars.get("content").unwrap(), "1.2.3");
    }

    #[test]
    fn test_file_not_found() {
        let tmp = TempDir::new().unwrap();
        let result = evaluate(tmp.path(), Search::Current, "nonexistent", false);
        assert!(result.is_none());
    }

    #[test]
    fn test_file_in_ancestor() {
        let tmp = TempDir::new().unwrap();
        let file_path = tmp.path().join("Makefile");
        fs::File::create(&file_path).unwrap();

        let subdir = tmp.path().join("src");
        fs::create_dir(&subdir).unwrap();

        let result = evaluate(&subdir, Search::Up, "Makefile", false).unwrap();
        assert_eq!(result.vars.get("filename").unwrap(), "Makefile");
    }
}
