//! Helper functions for generating test fixtures and configs programmatically.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use termtitle::config::{Config, RuleConfig};

/// Generate a TOML config string with the specified number of rules.
///
/// Creates a mix of rule types to simulate realistic configs:
/// - JSON rules (package.json-like)
/// - TOML rules (Cargo.toml-like)
/// - file_exists rules
/// - directory_name rules
pub fn generate_config_toml(rule_count: usize) -> String {
    let mut config = String::from(
        r#"shell_timeout_ms = 500
fallback_title = "{dir}"
default_targets = ["both"]

"#,
    );

    for i in 0..rule_count {
        let rule = match i % 4 {
            0 => format!(
                r#"[[rules]]
filename = "package{}.json"
path = "name"
name = "json-rule-{}"
search = "up"

"#,
                i, i
            ),
            1 => format!(
                r#"[[rules]]
filename = "config{}.toml"
path = "package.name"
name = "toml-rule-{}"
search = "up"

"#,
                i, i
            ),
            2 => format!(
                r#"[[rules]]
type = "file_exists"
filename = "marker{}.txt"
name = "file-exists-rule-{}"
search = "up"

"#,
                i, i
            ),
            _ => format!(
                r#"[[rules]]
type = "directory_name"
name = "dir-rule-{}"

"#,
                i
            ),
        };
        config.push_str(&rule);
    }

    config
}

/// Generate a Config struct with a mixed ruleset.
pub fn generate_mixed_ruleset(rule_count: usize) -> Config {
    let mut rules = Vec::with_capacity(rule_count);

    for i in 0..rule_count {
        let rule = match i % 5 {
            0 => RuleConfig {
                rule_type: None, // inferred from .json
                search: Some("up".to_string()),
                template: None,
                targets: None,
                name: Some(format!("json-rule-{}", i)),
                filename: Some("package.json".to_string()),
                command: None,
                timeout_ms: None,
                env_name: None,
                path: Some("name".to_string()),
                paths: None,
                components: None,
                require_all: None,
            },
            1 => RuleConfig {
                rule_type: None, // inferred from .toml
                search: Some("up".to_string()),
                template: None,
                targets: None,
                name: Some(format!("toml-rule-{}", i)),
                filename: Some("Cargo.toml".to_string()),
                command: None,
                timeout_ms: None,
                env_name: None,
                path: Some("package.name".to_string()),
                paths: None,
                components: None,
                require_all: None,
            },
            2 => RuleConfig {
                rule_type: Some("file_exists".to_string()),
                search: Some("up".to_string()),
                template: Some("{filename} in {dir}".to_string()),
                targets: None,
                name: Some(format!("file-exists-{}", i)),
                filename: Some("Makefile".to_string()),
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
                components: None,
                require_all: None,
            },
            3 => {
                // Compound rule
                let mut components = HashMap::new();
                components.insert(
                    "pkg".to_string(),
                    RuleConfig {
                        rule_type: None,
                        filename: Some("package.json".to_string()),
                        paths: Some(vec!["name".to_string(), "version".to_string()]),
                        search: Some("current".to_string()),
                        template: None,
                        targets: None,
                        name: None,
                                command: None,
                        timeout_ms: None,
                        env_name: None,
                        path: None,
                        components: None,
                        require_all: None,
                    },
                );
                RuleConfig {
                    rule_type: Some("compound".to_string()),
                    name: Some(format!("compound-{}", i)),
                    template: Some("{pkg.name} v{pkg.version}".to_string()),
                    components: Some(components),
                    require_all: Some(false),
                    search: None,
                    targets: None,
                        filename: None,
                    command: None,
                    timeout_ms: None,
                    env_name: None,
                    path: None,
                    paths: None,
                }
            }
            _ => RuleConfig {
                rule_type: Some("directory_name".to_string()),
                search: None,
                template: None,
                targets: None,
                name: Some(format!("dir-rule-{}", i)),
                filename: None,
                command: None,
                timeout_ms: None,
                env_name: None,
                path: None,
                paths: None,
                components: None,
                require_all: None,
            },
        };
        rules.push(rule);
    }

    Config {
        shell_timeout_ms: 500,
        fallback_title: "{dir}".to_string(),
        default_targets: vec!["both".to_string()],
        rules,
    }
}

/// Generate a package.json with the specified number of dependencies.
pub fn generate_package_json(dep_count: usize) -> String {
    let mut deps = Vec::with_capacity(dep_count);
    for i in 0..dep_count {
        deps.push(format!(r#""dep-{}": "^1.0.0""#, i));
    }

    format!(
        r#"{{
  "name": "benchmark-project",
  "version": "1.0.0",
  "description": "A benchmark test project",
  "main": "index.js",
  "scripts": {{
    "build": "tsc",
    "test": "jest",
    "lint": "eslint ."
  }},
  "dependencies": {{
    {}
  }},
  "devDependencies": {{
    "typescript": "^5.0.0",
    "jest": "^29.0.0"
  }},
  "repository": {{
    "type": "git",
    "url": "https://github.com/example/benchmark"
  }},
  "keywords": ["benchmark", "test"],
  "author": "Benchmark Author",
  "license": "MIT"
}}"#,
        deps.join(",\n    ")
    )
}

/// Generate a Cargo.toml with the specified number of dependencies.
pub fn generate_cargo_toml(dep_count: usize) -> String {
    let mut deps = Vec::with_capacity(dep_count);
    for i in 0..dep_count {
        deps.push(format!(r#"dep-{} = "1.0""#, i));
    }

    format!(
        r#"[package]
name = "benchmark-crate"
version = "0.1.0"
edition = "2021"
description = "A benchmark test crate"
authors = ["Benchmark Author <benchmark@example.com>"]
license = "MIT"
repository = "https://github.com/example/benchmark"
keywords = ["benchmark", "test"]

[dependencies]
{}

[dev-dependencies]
criterion = "0.5"
tempfile = "3"
"#,
        deps.join("\n")
    )
}

/// Setup a realistic project structure for end-to-end benchmarks.
pub fn setup_realistic_project(root: &Path) {
    // Create package.json at root
    let pkg_content = generate_package_json(20);
    fs::write(root.join("package.json"), pkg_content).unwrap();

    // Create Cargo.toml (simulating a Rust project too)
    let cargo_content = generate_cargo_toml(10);
    fs::write(root.join("Cargo.toml"), cargo_content).unwrap();

    // Create common project files
    fs::write(root.join("README.md"), "# Benchmark Project\n").unwrap();
    fs::write(root.join(".gitignore"), "node_modules/\ntarget/\n").unwrap();

    // Create source directories
    let src_dirs = [
        "src",
        "src/components",
        "src/components/ui",
        "src/utils",
        "src/lib",
        "tests",
        "docs",
    ];

    for dir in src_dirs {
        fs::create_dir_all(root.join(dir)).unwrap();
    }

    // Create some source files
    fs::write(root.join("src/index.ts"), "export {};\n").unwrap();
    fs::write(root.join("src/components/ui/Button.tsx"), "export {};\n").unwrap();
}
