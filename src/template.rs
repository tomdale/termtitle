//! Template string interpolation for title formatting.

use std::collections::HashMap;

/// Create a variables map from common fields
pub fn vars_builder() -> VarsBuilder {
    VarsBuilder::new()
}

pub struct VarsBuilder {
    vars: HashMap<String, String>,
}

impl VarsBuilder {
    pub fn new() -> Self {
        Self {
            vars: HashMap::new(),
        }
    }

    pub fn dir(mut self, dir: &str) -> Self {
        self.vars.insert("dir".to_string(), dir.to_string());
        self
    }

    pub fn name(mut self, name: &str) -> Self {
        self.vars.insert("name".to_string(), name.to_string());
        self
    }

    pub fn repo(mut self, repo: &str) -> Self {
        self.vars.insert("repo".to_string(), repo.to_string());
        self
    }

    pub fn branch(mut self, branch: &str) -> Self {
        self.vars.insert("branch".to_string(), branch.to_string());
        self
    }

    pub fn value(mut self, value: &str) -> Self {
        self.vars.insert("value".to_string(), value.to_string());
        self
    }

    pub fn filename(mut self, filename: &str) -> Self {
        self.vars.insert("filename".to_string(), filename.to_string());
        self
    }

    pub fn content(mut self, content: &str) -> Self {
        self.vars.insert("content".to_string(), content.to_string());
        self
    }

    pub fn r#match(mut self, match_value: &str) -> Self {
        self.vars.insert("match".to_string(), match_value.to_string());
        self
    }

    pub fn hostname(mut self, hostname: &str) -> Self {
        self.vars.insert("hostname".to_string(), hostname.to_string());
        self
    }

    pub fn commit(mut self, commit: &str) -> Self {
        self.vars.insert("commit".to_string(), commit.to_string());
        self
    }

    pub fn status(mut self, status: &str) -> Self {
        self.vars.insert("status".to_string(), status.to_string());
        self
    }

    pub fn remote(mut self, remote: &str) -> Self {
        self.vars.insert("remote".to_string(), remote.to_string());
        self
    }

    pub fn upstream(mut self, upstream: &str) -> Self {
        self.vars.insert("upstream".to_string(), upstream.to_string());
        self
    }

    /// Add an arbitrary key-value pair
    pub fn var(mut self, key: &str, value: &str) -> Self {
        self.vars.insert(key.to_string(), value.to_string());
        self
    }

    pub fn build(self) -> HashMap<String, String> {
        self.vars
    }
}

impl Default for VarsBuilder {
    fn default() -> Self {
        Self::new()
    }
}
