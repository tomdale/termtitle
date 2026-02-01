//! Git repository provider - gets repo name and branch.

use std::path::Path;
use std::process::Command;

use super::{dir_name, ProviderResult};
use crate::template::vars_builder;
use crate::template_ast::{extract_all_variables, parse_template};

/// Evaluate the git_repo rule
pub fn evaluate(cwd: &Path, template: Option<&str>) -> Option<ProviderResult> {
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

    // Check if template contains placeholders and gather variables conditionally
    if let Some(tmpl) = template {
        let nodes = parse_template(tmpl);
        let placeholders = extract_all_variables(&nodes);

        if placeholders.iter().any(|p| p == "branch") {
            if let Some(branch) = get_branch(cwd) {
                builder = builder.branch(&branch);
            }
        }

        if placeholders.iter().any(|p| p == "commit") {
            if let Some(commit) = get_commit(cwd) {
                builder = builder.commit(&commit);
            }
        }

        if placeholders.iter().any(|p| p == "status") {
            if let Some(status) = get_status(cwd) {
                builder = builder.status(&status);
            }
        }

        if placeholders.iter().any(|p| p == "remote") {
            if let Some(remote) = get_remote(cwd) {
                builder = builder.remote(&remote);
            }
        }

        if placeholders.iter().any(|p| p == "upstream") {
            if let Some(upstream) = get_upstream(cwd) {
                builder = builder.upstream(&upstream);
            }
        }

        if placeholders.iter().any(|p| p == "staged") {
            if let Some(val) = get_staged_count(cwd) {
                builder = builder.var("staged", &val);
            }
        }

        if placeholders.iter().any(|p| p == "modified") {
            if let Some(val) = get_modified_count(cwd) {
                builder = builder.var("modified", &val);
            }
        }

        if placeholders.iter().any(|p| p == "untracked") {
            if let Some(val) = get_untracked_count(cwd) {
                builder = builder.var("untracked", &val);
            }
        }

        if placeholders.iter().any(|p| p == "ahead") {
            if let Some(val) = get_ahead_count(cwd) {
                builder = builder.var("ahead", &val);
            }
        }

        if placeholders.iter().any(|p| p == "behind") {
            if let Some(val) = get_behind_count(cwd) {
                builder = builder.var("behind", &val);
            }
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

    // Fallback for repos without commits - symbolic-ref works even with no commits
    let output = Command::new("git")
        .args(["symbolic-ref", "--short", "HEAD"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !branch.is_empty() {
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

/// Get the short commit SHA (7 characters)
fn get_commit(cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let commit = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !commit.is_empty() {
            return Some(commit);
        }
    }

    None
}

/// Get the repository status (clean or dirty)
fn get_status(cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let status_output = String::from_utf8_lossy(&output.stdout);
        let status = if status_output.trim().is_empty() {
            "clean"
        } else {
            "dirty"
        };
        return Some(status.to_string());
    }

    None
}

/// Get the remote name (typically "origin")
fn get_remote(cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["remote"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let remotes = String::from_utf8_lossy(&output.stdout);
        // Return the first remote (usually "origin")
        let first_remote = remotes.lines().next()?.trim();
        if !first_remote.is_empty() {
            return Some(first_remote.to_string());
        }
    }

    None
}

/// Get the upstream tracking branch name
fn get_upstream(cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "@{upstream}"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let upstream = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !upstream.is_empty() {
            return Some(upstream);
        }
    }

    None
}

/// Get the count of staged files (M/A/D in first column)
fn get_staged_count(cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let status_output = String::from_utf8_lossy(&output.stdout);
        let count = status_output
            .lines()
            .filter(|line| {
                if let Some(first_char) = line.chars().next() {
                    matches!(first_char, 'M' | 'A' | 'D')
                } else {
                    false
                }
            })
            .count();
        return Some(count.to_string());
    }

    None
}

/// Get the count of modified files (M/D in second column)
fn get_modified_count(cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let status_output = String::from_utf8_lossy(&output.stdout);
        let count = status_output
            .lines()
            .filter(|line| {
                if line.len() > 1 {
                    let second_char = line.chars().nth(1).unwrap();
                    matches!(second_char, 'M' | 'D')
                } else {
                    false
                }
            })
            .count();
        return Some(count.to_string());
    }

    None
}

/// Get the count of untracked files (?? prefix)
fn get_untracked_count(cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let status_output = String::from_utf8_lossy(&output.stdout);
        let count = status_output
            .lines()
            .filter(|line| line.starts_with("??"))
            .count();
        return Some(count.to_string());
    }

    None
}

/// Get the count of commits ahead of upstream
fn get_ahead_count(cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["rev-list", "HEAD...@{upstream}", "--count"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let count = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !count.is_empty() {
            return Some(count);
        }
    }

    None
}

/// Get the count of commits behind upstream
fn get_behind_count(cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["rev-list", "@{upstream}...HEAD", "--count"])
        .current_dir(cwd)
        .output()
        .ok()?;

    if output.status.success() {
        let count = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !count.is_empty() {
            return Some(count);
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
        let result = evaluate(tmp.path(), Some("{repo} - {branch}"));
        assert!(result.is_none());
    }

    #[test]
    fn test_in_git_repo_without_branch_template() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo}"));

        if let Some(res) = result {
            // Should have repo and dir variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            // Should NOT have branch variable since template doesn't request it
            assert!(!res.vars.contains_key("branch"));
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_in_git_repo_with_branch_template() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo} - {branch}"));

        if let Some(res) = result {
            // Should have repo, dir, and branch variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            // Should have branch variable since template requests it
            assert!(res.vars.contains_key("branch"));
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_in_git_repo_with_no_template() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), None);

        if let Some(res) = result {
            // Should have repo and dir variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            // Should NOT have branch variable since no template was provided
            assert!(!res.vars.contains_key("branch"));
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_in_git_repo_with_commit_template() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo} @ {commit}"));

        if let Some(res) = result {
            // Should have repo, dir, and commit variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            assert!(res.vars.contains_key("commit"));
            // Commit should be 7 characters
            let commit = res.vars.get("commit").unwrap();
            assert_eq!(commit.len(), 7);
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_in_git_repo_with_status_template() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo} [{status}]"));

        if let Some(res) = result {
            // Should have repo, dir, and status variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            assert!(res.vars.contains_key("status"));
            // Status should be either "clean" or "dirty"
            let status = res.vars.get("status").unwrap();
            assert!(status == "clean" || status == "dirty");
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_in_git_repo_with_remote_template() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo} on {remote}"));

        if let Some(res) = result {
            // Should have repo, dir, and remote variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            // Remote might not exist for all repos
            if res.vars.contains_key("remote") {
                let remote = res.vars.get("remote").unwrap();
                assert!(!remote.is_empty());
            }
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_in_git_repo_with_upstream_template() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo} tracking {upstream}"));

        if let Some(res) = result {
            // Should have repo and dir variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            // Upstream might not exist for all branches
            if res.vars.contains_key("upstream") {
                let upstream = res.vars.get("upstream").unwrap();
                assert!(!upstream.is_empty());
            }
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_in_git_repo_with_all_variables() {
        // Test that all variables work together
        let result = evaluate(
            Path::new("."),
            Some("{repo}:{branch}@{commit} [{status}] {remote}/{upstream}"),
        );

        if let Some(res) = result {
            // Should have all basic variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            assert!(res.vars.contains_key("branch"));
            assert!(res.vars.contains_key("commit"));
            assert!(res.vars.contains_key("status"));
            // Remote and upstream are optional
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_variables_not_gathered_without_placeholder() {
        // Variables should only be gathered if their placeholder exists in template
        let result = evaluate(Path::new("."), Some("{repo}"));

        if let Some(res) = result {
            // Should only have repo and dir
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            // Should NOT have any other variables
            assert!(!res.vars.contains_key("branch"));
            assert!(!res.vars.contains_key("commit"));
            assert!(!res.vars.contains_key("status"));
            assert!(!res.vars.contains_key("remote"));
            assert!(!res.vars.contains_key("upstream"));
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_variables_gathered_with_modifiers() {
        // Variables should be gathered even when using modifiers like |icon:...
        let result = evaluate(
            Path::new("."),
            Some("{repo} {status|icon:clean=c,dirty=d}"),
        );

        if let Some(res) = result {
            // Should have repo, dir, and status variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            // status should be gathered even with the |icon modifier
            assert!(
                res.vars.contains_key("status"),
                "status var should be populated when using {{status|icon:...}}"
            );
            let status = res.vars.get("status").unwrap();
            assert!(status == "clean" || status == "dirty");
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_staged_variable() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo} staged:{staged}"));

        if let Some(res) = result {
            // Should have repo, dir, and staged variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            assert!(res.vars.contains_key("staged"));
            // Staged should be a numeric string
            let staged = res.vars.get("staged").unwrap();
            assert!(staged.parse::<usize>().is_ok());
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_modified_variable() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo} modified:{modified}"));

        if let Some(res) = result {
            // Should have repo, dir, and modified variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            assert!(res.vars.contains_key("modified"));
            // Modified should be a numeric string
            let modified = res.vars.get("modified").unwrap();
            assert!(modified.parse::<usize>().is_ok());
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_untracked_variable() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo} untracked:{untracked}"));

        if let Some(res) = result {
            // Should have repo, dir, and untracked variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            assert!(res.vars.contains_key("untracked"));
            // Untracked should be a numeric string
            let untracked = res.vars.get("untracked").unwrap();
            assert!(untracked.parse::<usize>().is_ok());
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_ahead_variable() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo} ahead:{ahead}"));

        if let Some(res) = result {
            // Should have repo and dir variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            // Ahead might not exist for branches without upstream
            if res.vars.contains_key("ahead") {
                let ahead = res.vars.get("ahead").unwrap();
                assert!(ahead.parse::<usize>().is_ok());
            }
        }
        // If not in a git repo, test is skipped
    }

    #[test]
    fn test_behind_variable() {
        // This test should work in the termtitle repo itself
        let result = evaluate(Path::new("."), Some("{repo} behind:{behind}"));

        if let Some(res) = result {
            // Should have repo and dir variables
            assert!(res.vars.contains_key("repo"));
            assert!(res.vars.contains_key("dir"));
            // Behind might not exist for branches without upstream
            if res.vars.contains_key("behind") {
                let behind = res.vars.get("behind").unwrap();
                assert!(behind.parse::<usize>().is_ok());
            }
        }
        // If not in a git repo, test is skipped
    }
}
