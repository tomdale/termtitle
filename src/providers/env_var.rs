//! Environment variable provider - gets value from environment.

use std::env;
use std::path::Path;

use super::{dir_name, ProviderResult};
use crate::template::vars_builder;

/// Evaluate the env_var rule
pub fn evaluate(cwd: &Path, var_name: &str) -> Option<ProviderResult> {
    let value = env::var(var_name).ok()?;

    if value.is_empty() {
        return None;
    }

    let dir_str = dir_name(cwd);

    // Also get hostname for SSH-aware templates
    let hostname = env::var("HOSTNAME")
        .or_else(|_| env::var("HOST"))
        .unwrap_or_else(|_| {
            gethostname().unwrap_or_else(|| "unknown".to_string())
        });

    Some(ProviderResult {
        matched_dir: cwd.to_string_lossy().to_string(),
        vars: vars_builder()
            .value(&value)
            .dir(&dir_str)
            .hostname(&hostname)
            .build(),
    })
}

/// Get the system hostname
fn gethostname() -> Option<String> {
    use std::process::Command;

    let output = Command::new("hostname")
        .output()
        .ok()?;

    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_env_var_exists() {
        env::set_var("TEST_TERMTITLE_VAR", "test_value");
        let path = PathBuf::from("/tmp");
        let result = evaluate(&path, "TEST_TERMTITLE_VAR").unwrap();
        assert_eq!(result.vars.get("value").unwrap(), "test_value");
        env::remove_var("TEST_TERMTITLE_VAR");
    }

    #[test]
    fn test_env_var_not_found() {
        let path = PathBuf::from("/tmp");
        let result = evaluate(&path, "NONEXISTENT_VAR_12345");
        assert!(result.is_none());
    }
}
