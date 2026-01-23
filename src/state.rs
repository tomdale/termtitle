//! State caching to avoid redundant terminal updates.

use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Cached state from last apply
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    /// The directory where termtitle was last run
    pub cwd: String,
    /// The title that was set
    pub title: String,
    /// Hash of relevant content (for invalidation)
    pub content_hash: Option<String>,
}

impl State {
    /// Load cached state from disk
    pub fn load() -> Option<Self> {
        let path = Self::cache_path()?;
        let content = fs::read_to_string(&path).ok()?;
        serde_json::from_str(&content).ok()
    }

    /// Save state to disk
    pub fn save(&self) -> std::io::Result<()> {
        if let Some(path) = Self::cache_path() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let content = serde_json::to_string(self)?;
            fs::write(&path, content)?;
        }
        Ok(())
    }

    /// Clear cached state
    pub fn clear() -> std::io::Result<()> {
        if let Some(path) = Self::cache_path() {
            if path.exists() {
                fs::remove_file(&path)?;
            }
        }
        Ok(())
    }

    /// Get the cache file path (~/.cache/termtitle/state.json)
    fn cache_path() -> Option<PathBuf> {
        BaseDirs::new().map(|dirs| {
            dirs.home_dir()
                .join(".cache")
                .join("termtitle")
                .join("state.json")
        })
    }

    /// Check if this state matches the current context
    pub fn matches(&self, cwd: &str, title: &str) -> bool {
        self.cwd == cwd && self.title == title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_state_matches() {
        let state = State {
            cwd: "/home/user/project".to_string(),
            title: "myproject".to_string(),
            content_hash: None,
        };

        assert!(state.matches("/home/user/project", "myproject"));
        assert!(!state.matches("/home/user/other", "myproject"));
        assert!(!state.matches("/home/user/project", "other"));
    }
}
