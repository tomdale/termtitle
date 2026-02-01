//! Directory name provider - uses the current directory basename.

use std::path::Path;

use super::{dir_name, ProviderResult, Search, walk_dirs};
use crate::template::vars_builder;

/// Evaluate the directory_name rule
pub fn evaluate(cwd: &Path, search: Search) -> Option<ProviderResult> {
    let dirs = walk_dirs(cwd, search);

    // For directory_name, we always match on the first directory checked
    // (usually current directory)
    let matched_dir = dirs.first()?;
    let name = dir_name(matched_dir);

    if name.is_empty() {
        return None;
    }

    Some(ProviderResult {
        matched_dir: matched_dir.to_string_lossy().to_string(),
        vars: vars_builder().dir(&name).build(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_directory_name() {
        let path = PathBuf::from("/home/user/projects/myapp");
        let result = evaluate(&path, Search::Current).unwrap();
        assert_eq!(result.vars.get("dir").unwrap(), "myapp");
    }
}
