//! File exists provider - checks for presence of a file.

use std::fs;
use std::path::Path;

use super::{dir_name, ProviderResult, Search, walk_dirs};
use crate::template::vars_builder;

/// Check if a filename contains glob metacharacters
fn is_glob_pattern(filename: &str) -> bool {
    filename.contains('*') || filename.contains('?')
}

/// Evaluate the file_exists rule
pub fn evaluate(
    cwd: &Path,
    search: Search,
    filename: &str,
    use_content: bool,
) -> Option<ProviderResult> {
    let dirs = walk_dirs(cwd, search);

    // Check if filename is a glob pattern
    if is_glob_pattern(filename) {
        // Use glob matching
        for dir in dirs {
            let pattern_path = dir.join(filename);
            let pattern_str = pattern_path.to_string_lossy();

            if let Ok(entries) = glob::glob(&pattern_str) {
                // Find the first matching file
                for entry in entries.flatten() {
                    if entry.is_file() {
                        // Extract the matched filename stem (without extension)
                        let matched_stem = entry.file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("");

                        let dir_str = dir_name(&dir);
                        let mut builder = vars_builder()
                            .filename(filename)
                            .dir(&dir_str)
                            .var("match", matched_stem);

                        if use_content {
                            if let Ok(content) = fs::read_to_string(&entry) {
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
            }
        }
    } else {
        // Use exact matching (original behavior)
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

    #[test]
    fn test_glob_pattern_wildcard() {
        let tmp = TempDir::new().unwrap();
        fs::File::create(tmp.path().join("config.yaml")).unwrap();
        fs::File::create(tmp.path().join("config.yml")).unwrap();
        fs::File::create(tmp.path().join("settings.json")).unwrap();

        let result = evaluate(tmp.path(), Search::Current, "config.*", false).unwrap();
        assert_eq!(result.vars.get("filename").unwrap(), "config.*");
        // Should match "config" as the stem (without extension)
        assert_eq!(result.vars.get("match").unwrap(), "config");
    }

    #[test]
    fn test_glob_pattern_question_mark() {
        let tmp = TempDir::new().unwrap();
        fs::File::create(tmp.path().join("test1.txt")).unwrap();
        fs::File::create(tmp.path().join("test2.txt")).unwrap();

        let result = evaluate(tmp.path(), Search::Current, "test?.txt", false).unwrap();
        assert_eq!(result.vars.get("filename").unwrap(), "test?.txt");
        // Should match either "test1" or "test2" as the stem
        let matched = result.vars.get("match").unwrap();
        assert!(matched == "test1" || matched == "test2");
    }

    #[test]
    fn test_glob_pattern_no_match() {
        let tmp = TempDir::new().unwrap();
        fs::File::create(tmp.path().join("other.txt")).unwrap();

        let result = evaluate(tmp.path(), Search::Current, "config.*", false);
        assert!(result.is_none());
    }

    #[test]
    fn test_glob_pattern_with_content() {
        let tmp = TempDir::new().unwrap();
        let file_path = tmp.path().join("version.txt");
        let mut file = fs::File::create(&file_path).unwrap();
        writeln!(file, "2.5.0").unwrap();

        let result = evaluate(tmp.path(), Search::Current, "version.*", true).unwrap();
        assert_eq!(result.vars.get("match").unwrap(), "version");
        assert_eq!(result.vars.get("content").unwrap(), "2.5.0");
    }

    #[test]
    fn test_glob_pattern_in_ancestor() {
        let tmp = TempDir::new().unwrap();
        fs::File::create(tmp.path().join("config.yaml")).unwrap();

        let subdir = tmp.path().join("src");
        fs::create_dir(&subdir).unwrap();

        let result = evaluate(&subdir, Search::Up, "config.*", false).unwrap();
        assert_eq!(result.vars.get("match").unwrap(), "config");
    }

    #[test]
    fn test_is_glob_pattern() {
        assert!(is_glob_pattern("*.txt"));
        assert!(is_glob_pattern("test?.md"));
        assert!(is_glob_pattern("config.*"));
        assert!(!is_glob_pattern("Makefile"));
        assert!(!is_glob_pattern("config.yaml"));
    }

    #[test]
    fn test_glob_pattern_matches_single_file() {
        let tmp = TempDir::new().unwrap();
        fs::File::create(tmp.path().join("MyApp.xcodeproj")).unwrap();

        let result = evaluate(tmp.path(), Search::Current, "*.xcodeproj", false).unwrap();
        assert_eq!(result.vars.get("filename").unwrap(), "*.xcodeproj");
        assert_eq!(result.vars.get("match").unwrap(), "MyApp");
    }

    #[test]
    fn test_glob_pattern_multiple_matches() {
        let tmp = TempDir::new().unwrap();
        // Create multiple matching files
        fs::File::create(tmp.path().join("Zebra.xcodeproj")).unwrap();
        fs::File::create(tmp.path().join("Alpha.xcodeproj")).unwrap();
        fs::File::create(tmp.path().join("Beta.xcodeproj")).unwrap();

        let result = evaluate(tmp.path(), Search::Current, "*.xcodeproj", false).unwrap();
        // glob::glob returns entries in filesystem order, which is typically alphabetical
        // The first match found should be returned
        let matched = result.vars.get("match").unwrap();
        assert!(matched == "Alpha" || matched == "Beta" || matched == "Zebra");
    }

    #[test]
    fn test_exact_filename_still_works() {
        let tmp = TempDir::new().unwrap();
        fs::File::create(tmp.path().join("Makefile")).unwrap();
        fs::File::create(tmp.path().join("Makefile.bak")).unwrap();

        // Exact filename should match only "Makefile", not "Makefile.bak"
        let result = evaluate(tmp.path(), Search::Current, "Makefile", false).unwrap();
        assert_eq!(result.vars.get("filename").unwrap(), "Makefile");
        // Should not have a "match" variable for exact matches
        assert!(!result.vars.contains_key("match"));
    }
}
