//! Git repository provider - gets repo name and branch.

use std::path::Path;
use std::process::Command;

use super::{dir_name, ProviderResult};
use crate::template::vars_builder;

/// Evaluate the git_repo rule
pub fn evaluate(cwd: &Path, include_branch: bool) -> Option<ProviderResult> {
    // Get the git root directory
    let output = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let git_root = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let git_root_path = Path::new(&git_root);
    let repo_name = dir_name(git_root_path);

    let mut builder = vars_builder().repo(&repo_name).dir(&repo_name);

    if include_branch {
        if let Some(branch) = get_branch(cwd) {
            builder = builder.branch(&branch);
        }
    }

    Some(ProviderResult {
        matched_dir: git_root,
        vars: builder.build(),
    })
}

/// Get the current git branch name
fn get_branch(cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !branch.is_empty() && branch != "HEAD" {
            return Some(branch);
        }
    }

    // Fallback for detached HEAD - try to get short SHA
    let output = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let sha = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !sha.is_empty() {
            return Some(sha);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_not_a_git_repo() {
        let tmp = tempfile::TempDir::new().unwrap();
        let result = evaluate(tmp.path(), true);
        assert!(result.is_none());
    }
}
