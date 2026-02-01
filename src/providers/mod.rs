//! Rule type implementations (providers).

pub mod directory_name;
pub mod env_var;
pub mod file_exists;
pub mod git;
pub mod path_expr;
pub mod shell_command;
pub mod structured_file;

use std::collections::HashMap;
use std::path::Path;

/// Result of evaluating a provider
#[derive(Debug, Clone)]
pub struct ProviderResult {
    /// The directory where the match was found
    pub matched_dir: String,
    /// Template variables available for this result
    pub vars: HashMap<String, String>,
}

/// Search mode for rule evaluation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    /// Only check current directory
    Current,
    /// Walk up the directory tree
    Up,
    /// Skip current directory, only search parent directories
    Parent,
}

impl Search {
    pub fn parse(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "current" => Search::Current,
            "parent" => Search::Parent,
            _ => Search::Up,
        }
    }
}

/// Walk directories according to search mode, starting from the given path
pub fn walk_dirs(start: &Path, search: Search) -> Vec<std::path::PathBuf> {
    match search {
        Search::Current => vec![start.to_path_buf()],
        Search::Up => {
            let mut dirs = Vec::new();
            let mut current = Some(start.to_path_buf());
            while let Some(dir) = current {
                dirs.push(dir.clone());
                current = dir.parent().map(|p| p.to_path_buf());
            }
            dirs
        }
        Search::Parent => {
            let mut dirs = Vec::new();
            let mut current = start.parent().map(|p| p.to_path_buf());
            while let Some(dir) = current {
                dirs.push(dir.clone());
                current = dir.parent().map(|p| p.to_path_buf());
            }
            dirs
        }
    }
}

/// Get the directory name (basename) from a path
pub fn dir_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string()
}
