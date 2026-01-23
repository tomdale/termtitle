//! Shell command provider - runs arbitrary commands.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::{dir_name, ProviderResult};
use crate::template::vars_builder;

/// Evaluate the shell_command rule
pub fn evaluate(cwd: &Path, command: &str, timeout_ms: u64) -> Option<ProviderResult> {
    let output = run_with_timeout(cwd, command, timeout_ms)?;

    if output.is_empty() {
        return None;
    }

    let dir_str = dir_name(cwd);

    Some(ProviderResult {
        matched_dir: cwd.to_string_lossy().to_string(),
        vars: vars_builder().value(&output).dir(&dir_str).build(),
    })
}

/// Run a shell command with timeout
fn run_with_timeout(cwd: &Path, command: &str, timeout_ms: u64) -> Option<String> {
    use std::io::Read;
    use std::process::Stdio;

    let mut child = Command::new("sh")
        .args(["-c", command])
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let timeout = Duration::from_millis(timeout_ms);
    let start = std::time::Instant::now();

    // Poll for completion with timeout
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    let mut output = String::new();
                    if let Some(mut stdout) = child.stdout.take() {
                        stdout.read_to_string(&mut output).ok()?;
                    }
                    // Return first line only, trimmed
                    return Some(output.lines().next().unwrap_or("").trim().to_string());
                }
                return None;
            }
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_simple_command() {
        let tmp = TempDir::new().unwrap();
        let result = evaluate(tmp.path(), "echo hello", 1000).unwrap();
        assert_eq!(result.vars.get("value").unwrap(), "hello");
    }

    #[test]
    fn test_failing_command() {
        let tmp = TempDir::new().unwrap();
        let result = evaluate(tmp.path(), "false", 1000);
        assert!(result.is_none());
    }

    #[test]
    fn test_multiline_output() {
        let tmp = TempDir::new().unwrap();
        let result = evaluate(tmp.path(), "echo 'line1\nline2'", 1000).unwrap();
        // Should only return first line
        assert_eq!(result.vars.get("value").unwrap(), "line1");
    }
}
