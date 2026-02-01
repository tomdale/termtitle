//! Criterion benchmarks for termtitle.
//!
//! Measures performance of config parsing, rule evaluation, and providers.
//! Run with: cargo bench
//!
//! The benchmarks create temporary directory structures to simulate real-world
//! scenarios where termtitle runs on every directory change.

use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

// Import termtitle modules
use termtitle::config::{Config, RuleConfig};
use termtitle::providers::{self, Search};
use termtitle::rules;
use termtitle::template_ast;

mod helpers;
use helpers::*;

// ============================================================================
// Config Parsing Benchmarks
// ============================================================================

fn bench_config_parsing(c: &mut Criterion) {
    let mut group = c.benchmark_group("config_parsing");

    for rule_count in [5, 20, 50] {
        let config_str = generate_config_toml(rule_count);

        group.throughput(Throughput::Bytes(config_str.len() as u64));
        group.bench_with_input(
            BenchmarkId::new("rules", rule_count),
            &config_str,
            |b, config| {
                b.iter(|| {
                    let parsed: Config = toml::from_str(black_box(config)).unwrap();
                    black_box(parsed)
                })
            },
        );
    }

    group.finish();
}

fn bench_config_load_with_validation(c: &mut Criterion) {
    let mut group = c.benchmark_group("config_load_validated");

    for rule_count in [5, 20, 50] {
        let config_str = generate_config_toml(rule_count);

        group.bench_with_input(
            BenchmarkId::new("rules", rule_count),
            &config_str,
            |b, config| {
                b.iter(|| {
                    let parsed: Config = toml::from_str(black_box(config)).unwrap();
                    parsed.validate().unwrap();
                    black_box(parsed)
                })
            },
        );
    }

    group.finish();
}

// ============================================================================
// Rule Evaluation Benchmarks
// ============================================================================

fn bench_rule_evaluation_simple(c: &mut Criterion) {
    let mut group = c.benchmark_group("rule_evaluation/simple");

    // Create a temp directory with a package.json
    let tmp = TempDir::new().unwrap();
    let pkg_path = tmp.path().join("package.json");
    fs::write(&pkg_path, r#"{"name": "bench-project", "version": "1.0.0"}"#).unwrap();

    // directory_name rule (simplest)
    let config_dir = Config {
        shell_timeout_ms: 500,
        fallback_title: "{dir}".to_string(),
        default_targets: vec!["both".to_string()],
        rules: vec![RuleConfig {
            rule_type: Some("directory_name".to_string()),
            search: Some("current".to_string()),
            template: None,
            targets: None,
            name: Some("directory".to_string()),
            filename: None,
            command: None,
            timeout_ms: None,
            env_name: None,
            path: None,
            paths: None,
            components: None,
            require_all: None,
        }],
    };

    group.bench_function("directory_name", |b| {
        b.iter(|| {
            let result = rules::evaluate(black_box(&config_dir), black_box(tmp.path()));
            black_box(result)
        })
    });

    // file_exists rule
    let config_file = Config {
        shell_timeout_ms: 500,
        fallback_title: "{dir}".to_string(),
        default_targets: vec!["both".to_string()],
        rules: vec![RuleConfig {
            rule_type: Some("file_exists".to_string()),
            search: Some("current".to_string()),
            template: Some("{filename}".to_string()),
            targets: None,
            name: Some("file_exists".to_string()),
            filename: Some("package.json".to_string()),
            command: None,
            timeout_ms: None,
            env_name: None,
            path: None,
            paths: None,
            components: None,
            require_all: None,
        }],
    };

    group.bench_function("file_exists", |b| {
        b.iter(|| {
            let result = rules::evaluate(black_box(&config_file), black_box(tmp.path()));
            black_box(result)
        })
    });

    // JSON rule (package.json)
    let config_json = Config {
        shell_timeout_ms: 500,
        fallback_title: "{dir}".to_string(),
        default_targets: vec!["both".to_string()],
        rules: vec![RuleConfig {
            rule_type: None, // inferred from filename
            search: Some("current".to_string()),
            template: None,
            targets: None,
            name: Some("package.json".to_string()),
            filename: Some("package.json".to_string()),
            command: None,
            timeout_ms: None,
            env_name: None,
            path: Some("name".to_string()),
            paths: None,
            components: None,
            require_all: None,
        }],
    };

    group.bench_function("json_single_path", |b| {
        b.iter(|| {
            let result = rules::evaluate(black_box(&config_json), black_box(tmp.path()));
            black_box(result)
        })
    });

    group.finish();
}

fn bench_rule_evaluation_compound(c: &mut Criterion) {
    let mut group = c.benchmark_group("rule_evaluation/compound");

    // Create a temp directory with package.json
    let tmp = TempDir::new().unwrap();
    let pkg_path = tmp.path().join("package.json");
    fs::write(
        &pkg_path,
        r#"{"name": "compound-project", "version": "2.0.0", "author": "Test"}"#,
    )
    .unwrap();

    // Compound rule with single component
    let mut components_single = HashMap::new();
    components_single.insert(
        "pkg".to_string(),
        RuleConfig {
            rule_type: None,
            filename: Some("package.json".to_string()),
            paths: Some(vec!["name".to_string()]),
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

    let config_compound_single = Config {
        shell_timeout_ms: 500,
        fallback_title: "{dir}".to_string(),
        default_targets: vec!["both".to_string()],
        rules: vec![RuleConfig {
            rule_type: Some("compound".to_string()),
            name: Some("compound-single".to_string()),
            template: Some("{pkg.name}".to_string()),
            components: Some(components_single),
            require_all: Some(false),
            search: None,
            targets: None,
            filename: None,
            command: None,
            timeout_ms: None,
            env_name: None,
            path: None,
            paths: None,
        }],
    };

    group.bench_function("compound_single_component", |b| {
        b.iter(|| {
            let result = rules::evaluate(black_box(&config_compound_single), black_box(tmp.path()));
            black_box(result)
        })
    });

    // Compound rule with multiple components and paths
    let mut components_multi = HashMap::new();
    components_multi.insert(
        "pkg".to_string(),
        RuleConfig {
            rule_type: None,
            filename: Some("package.json".to_string()),
            paths: Some(vec![
                "name".to_string(),
                "version".to_string(),
                "author".to_string(),
            ]),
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
    components_multi.insert(
        "dir".to_string(),
        RuleConfig {
            rule_type: Some("directory_name".to_string()),
            search: None,
            filename: None,
            paths: None,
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

    let config_compound_multi = Config {
        shell_timeout_ms: 500,
        fallback_title: "{dir}".to_string(),
        default_targets: vec!["both".to_string()],
        rules: vec![RuleConfig {
            rule_type: Some("compound".to_string()),
            name: Some("compound-multi".to_string()),
            template: Some("{pkg.name} v{pkg.version} by {pkg.author} in {dir.dir}".to_string()),
            components: Some(components_multi),
            require_all: Some(false),
            search: None,
            targets: None,
            filename: None,
            command: None,
            timeout_ms: None,
            env_name: None,
            path: None,
            paths: None,
        }],
    };

    group.bench_function("compound_multi_component", |b| {
        b.iter(|| {
            let result = rules::evaluate(black_box(&config_compound_multi), black_box(tmp.path()));
            black_box(result)
        })
    });

    group.finish();
}

fn bench_rule_evaluation_mixed_ruleset(c: &mut Criterion) {
    let mut group = c.benchmark_group("rule_evaluation/mixed_ruleset");

    // Create a realistic project structure
    let tmp = TempDir::new().unwrap();
    let pkg_path = tmp.path().join("package.json");
    fs::write(&pkg_path, r#"{"name": "mixed-project", "version": "1.0.0"}"#).unwrap();

    // Create configs with varying numbers of rules
    for rule_count in [5, 10, 20] {
        let config = generate_mixed_ruleset(rule_count);

        group.bench_with_input(
            BenchmarkId::new("rules", rule_count),
            &config,
            |b, config| {
                b.iter(|| {
                    let result = rules::evaluate(black_box(config), black_box(tmp.path()));
                    black_box(result)
                })
            },
        );
    }

    group.finish();
}

// ============================================================================
// Directory Depth Impact Benchmarks
// ============================================================================

fn bench_directory_depth(c: &mut Criterion) {
    let mut group = c.benchmark_group("directory_depth");

    // Create deep directory structure with package.json at root
    let tmp = TempDir::new().unwrap();
    let pkg_path = tmp.path().join("package.json");
    fs::write(&pkg_path, r#"{"name": "depth-project", "version": "1.0.0"}"#).unwrap();

    // Create nested directories
    let depths = [1, 5, 10, 20, 30];
    let mut deep_paths: Vec<PathBuf> = Vec::new();

    for depth in depths {
        let mut current = tmp.path().to_path_buf();
        for i in 0..depth {
            current = current.join(format!("dir{}", i));
        }
        fs::create_dir_all(&current).unwrap();
        deep_paths.push(current);
    }

    // Config with search: "up" (walks ancestors)
    let config_up = Config {
        shell_timeout_ms: 500,
        fallback_title: "{dir}".to_string(),
        default_targets: vec!["both".to_string()],
        rules: vec![RuleConfig {
            rule_type: None,
            search: Some("up".to_string()),
            template: None,
            targets: None,
            name: Some("package.json".to_string()),
            filename: Some("package.json".to_string()),
            command: None,
            timeout_ms: None,
            env_name: None,
            path: Some("name".to_string()),
            paths: None,
            components: None,
            require_all: None,
        }],
    };

    // Config with search: "current" (no ancestor walking)
    let config_current = Config {
        shell_timeout_ms: 500,
        fallback_title: "{dir}".to_string(),
        default_targets: vec!["both".to_string()],
        rules: vec![RuleConfig {
            rule_type: None,
            search: Some("current".to_string()),
            template: None,
            targets: None,
            name: Some("package.json".to_string()),
            filename: Some("package.json".to_string()),
            command: None,
            timeout_ms: None,
            env_name: None,
            path: Some("name".to_string()),
            paths: None,
            components: None,
            require_all: None,
        }],
    };

    // Benchmark search: "up" at different depths
    for (i, depth) in depths.iter().enumerate() {
        let path = &deep_paths[i];

        group.bench_with_input(
            BenchmarkId::new("search_up/depth", depth),
            path,
            |b, path| {
                b.iter(|| {
                    let result = rules::evaluate(black_box(&config_up), black_box(path));
                    black_box(result)
                })
            },
        );
    }

    // Benchmark search: "current" at different depths (should be constant time)
    for (i, depth) in depths.iter().enumerate() {
        let path = &deep_paths[i];

        group.bench_with_input(
            BenchmarkId::new("search_current/depth", depth),
            path,
            |b, path| {
                b.iter(|| {
                    let result = rules::evaluate(black_box(&config_current), black_box(path));
                    black_box(result)
                })
            },
        );
    }

    group.finish();
}

fn bench_directory_depth_file_exists(c: &mut Criterion) {
    let mut group = c.benchmark_group("directory_depth/file_exists");

    // Create deep directory structure with marker file at root
    let tmp = TempDir::new().unwrap();
    let marker_path = tmp.path().join(".project-root");
    fs::write(&marker_path, "marker").unwrap();

    // Create nested directories
    let depths = [1, 10, 20, 30];
    let mut deep_paths: Vec<PathBuf> = Vec::new();

    for depth in depths {
        let mut current = tmp.path().to_path_buf();
        for i in 0..depth {
            current = current.join(format!("level{}", i));
        }
        fs::create_dir_all(&current).unwrap();
        deep_paths.push(current);
    }

    // Direct provider benchmark (bypassing full rule evaluation)
    for (i, depth) in depths.iter().enumerate() {
        let path = &deep_paths[i];

        group.bench_with_input(
            BenchmarkId::new("provider/depth", depth),
            path,
            |b, path| {
                b.iter(|| {
                    let result = providers::file_exists::evaluate(
                        black_box(path),
                        Search::Up,
                        ".project-root",
                        false,
                    );
                    black_box(result)
                })
            },
        );
    }

    group.finish();
}

// ============================================================================
// Provider Performance Benchmarks
// ============================================================================

fn bench_provider_json(c: &mut Criterion) {
    let mut group = c.benchmark_group("providers/json");

    let tmp = TempDir::new().unwrap();

    // Small package.json
    let small_json = r#"{"name": "small", "version": "1.0.0"}"#;
    let small_path = tmp.path().join("small.json");
    fs::write(&small_path, small_json).unwrap();

    // Medium package.json (realistic)
    let medium_json = generate_package_json(10);
    let medium_path = tmp.path().join("medium.json");
    fs::write(&medium_path, &medium_json).unwrap();

    // Large package.json (many dependencies)
    let large_json = generate_package_json(100);
    let large_path = tmp.path().join("large.json");
    fs::write(&large_path, &large_json).unwrap();

    // Benchmark single path extraction
    group.bench_function("small/single_path", |b| {
        b.iter(|| {
            let result = providers::structured_file::evaluate(
                black_box(tmp.path()),
                Search::Current,
                "small.json",
                None,
                "name",
            );
            black_box(result)
        })
    });

    group.bench_function("medium/single_path", |b| {
        b.iter(|| {
            let result = providers::structured_file::evaluate(
                black_box(tmp.path()),
                Search::Current,
                "medium.json",
                None,
                "name",
            );
            black_box(result)
        })
    });

    group.bench_function("large/single_path", |b| {
        b.iter(|| {
            let result = providers::structured_file::evaluate(
                black_box(tmp.path()),
                Search::Current,
                "large.json",
                None,
                "name",
            );
            black_box(result)
        })
    });

    // Benchmark multi-path extraction
    let paths = vec![
        "name".to_string(),
        "version".to_string(),
        "description".to_string(),
    ];

    group.bench_function("medium/multi_path", |b| {
        b.iter(|| {
            let result = providers::structured_file::evaluate_with_paths(
                black_box(tmp.path()),
                Search::Current,
                "medium.json",
                None,
                "pkg",
                black_box(&paths),
            );
            black_box(result)
        })
    });

    group.finish();
}

fn bench_provider_toml(c: &mut Criterion) {
    let mut group = c.benchmark_group("providers/toml");

    let tmp = TempDir::new().unwrap();

    // Small Cargo.toml
    let small_toml = r#"
[package]
name = "small-crate"
version = "0.1.0"
"#;
    let small_path = tmp.path().join("small.toml");
    fs::write(&small_path, small_toml).unwrap();

    // Medium Cargo.toml (realistic)
    let medium_toml = generate_cargo_toml(10);
    let medium_path = tmp.path().join("medium.toml");
    fs::write(&medium_path, &medium_toml).unwrap();

    // Large Cargo.toml (many dependencies)
    let large_toml = generate_cargo_toml(50);
    let large_path = tmp.path().join("large.toml");
    fs::write(&large_path, &large_toml).unwrap();

    // Benchmark single path extraction
    group.bench_function("small/single_path", |b| {
        b.iter(|| {
            let result = providers::structured_file::evaluate(
                black_box(tmp.path()),
                Search::Current,
                "small.toml",
                Some("toml"),
                "package.name",
            );
            black_box(result)
        })
    });

    group.bench_function("medium/single_path", |b| {
        b.iter(|| {
            let result = providers::structured_file::evaluate(
                black_box(tmp.path()),
                Search::Current,
                "medium.toml",
                Some("toml"),
                "package.name",
            );
            black_box(result)
        })
    });

    group.bench_function("large/single_path", |b| {
        b.iter(|| {
            let result = providers::structured_file::evaluate(
                black_box(tmp.path()),
                Search::Current,
                "large.toml",
                Some("toml"),
                "package.name",
            );
            black_box(result)
        })
    });

    // Benchmark multi-path extraction
    let paths = vec![
        "package.name".to_string(),
        "package.version".to_string(),
        "package.description".to_string(),
    ];

    group.bench_function("medium/multi_path", |b| {
        b.iter(|| {
            let result = providers::structured_file::evaluate_with_paths(
                black_box(tmp.path()),
                Search::Current,
                "medium.toml",
                Some("toml"),
                "cargo",
                black_box(&paths),
            );
            black_box(result)
        })
    });

    group.finish();
}

fn bench_provider_directory_name(c: &mut Criterion) {
    let mut group = c.benchmark_group("providers/directory_name");

    let tmp = TempDir::new().unwrap();

    group.bench_function("evaluate", |b| {
        b.iter(|| {
            let result =
                providers::directory_name::evaluate(black_box(tmp.path()), Search::Current);
            black_box(result)
        })
    });

    group.finish();
}

// ============================================================================
// Template Interpolation Benchmarks
// ============================================================================

fn bench_template_interpolation(c: &mut Criterion) {
    let mut group = c.benchmark_group("template");

    let mut vars = HashMap::new();
    vars.insert("name".to_string(), "my-project".to_string());
    vars.insert("version".to_string(), "1.0.0".to_string());
    vars.insert("branch".to_string(), "main".to_string());
    vars.insert("pkg.name".to_string(), "my-project".to_string());
    vars.insert("pkg.version".to_string(), "1.0.0".to_string());
    vars.insert("git.branch".to_string(), "main".to_string());

    // AST-based simple template
    let simple_nodes = template_ast::parse_template("{name}");
    group.bench_function("ast/simple", |b| {
        b.iter(|| {
            let result = template_ast::interpolate_ast(black_box(&simple_nodes), black_box(&vars));
            black_box(result)
        })
    });

    // AST-based conditional segment
    let conditional_template = "{pkg.name}{ v{pkg.version}}{ [{git.branch}]}";
    let conditional_nodes = template_ast::parse_template(conditional_template);
    group.bench_function("ast/conditional", |b| {
        b.iter(|| {
            let result =
                template_ast::interpolate_ast(black_box(&conditional_nodes), black_box(&vars));
            black_box(result)
        })
    });

    // AST-based with modifiers
    let modifier_template = "{name|truncate:20}{ - {version|upper}}";
    let modifier_nodes = template_ast::parse_template(modifier_template);
    group.bench_function("ast/with_modifiers", |b| {
        b.iter(|| {
            let result =
                template_ast::interpolate_ast(black_box(&modifier_nodes), black_box(&vars));
            black_box(result)
        })
    });

    // Template parsing (one-time cost)
    group.bench_function("parse/simple", |b| {
        b.iter(|| {
            let nodes = template_ast::parse_template(black_box("{name}"));
            black_box(nodes)
        })
    });

    group.bench_function("parse/complex", |b| {
        b.iter(|| {
            let nodes = template_ast::parse_template(black_box(
                "{pkg.name|truncate:20}{ [{git.branch}]}{ - v{pkg.version}}",
            ));
            black_box(nodes)
        })
    });

    group.finish();
}

// ============================================================================
// Realistic End-to-End Benchmarks
// ============================================================================

fn bench_realistic_scenario(c: &mut Criterion) {
    let mut group = c.benchmark_group("realistic");

    // Create a realistic project structure
    let tmp = TempDir::new().unwrap();
    setup_realistic_project(tmp.path());

    // Default config (similar to what ships with termtitle)
    let default_config = Config::default();

    // Shallow directory (project root)
    group.bench_function("default_config/project_root", |b| {
        b.iter(|| {
            let result = rules::evaluate(black_box(&default_config), black_box(tmp.path()));
            black_box(result)
        })
    });

    // Nested source directory
    let src_path = tmp.path().join("src").join("components").join("ui");
    fs::create_dir_all(&src_path).unwrap();

    group.bench_function("default_config/nested_src", |b| {
        b.iter(|| {
            let result = rules::evaluate(black_box(&default_config), black_box(&src_path));
            black_box(result)
        })
    });

    // Deep node_modules path (common but shouldn't match package.json)
    let nm_path = tmp.path().join("node_modules").join("some-package").join("lib");
    fs::create_dir_all(&nm_path).unwrap();

    group.bench_function("default_config/node_modules", |b| {
        b.iter(|| {
            let result = rules::evaluate(black_box(&default_config), black_box(&nm_path));
            black_box(result)
        })
    });

    group.finish();
}

// ============================================================================
// Criterion Group Configuration
// ============================================================================

criterion_group!(
    config_benches,
    bench_config_parsing,
    bench_config_load_with_validation,
);

criterion_group!(
    rule_benches,
    bench_rule_evaluation_simple,
    bench_rule_evaluation_compound,
    bench_rule_evaluation_mixed_ruleset,
);

criterion_group!(
    depth_benches,
    bench_directory_depth,
    bench_directory_depth_file_exists,
);

criterion_group!(
    provider_benches,
    bench_provider_json,
    bench_provider_toml,
    bench_provider_directory_name,
);

criterion_group!(template_benches, bench_template_interpolation,);

criterion_group!(realistic_benches, bench_realistic_scenario,);

criterion_main!(
    config_benches,
    rule_benches,
    depth_benches,
    provider_benches,
    template_benches,
    realistic_benches,
);
