//! termtitle library - exposes modules for benchmarking and testing.
//!
//! This library crate exposes the core functionality of termtitle for use
//! in benchmarks and integration tests. The binary crate (main.rs) provides
//! the CLI interface.

pub mod config;
pub mod osc;
pub mod providers;
pub mod rules;
pub mod template;
pub mod template_ast;
