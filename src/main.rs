//! termtitle - Intelligently sets terminal window/tab titles based on configurable rules.

mod config;
mod osc;
mod providers;
mod rules;
mod template;

use clap::{Parser, Subcommand};
use std::env;
use std::path::PathBuf;

use config::Config;
use osc::TitleTarget;

#[derive(Parser)]
#[command(name = "termtitle")]
#[command(about = "Intelligently sets terminal titles based on configurable rules")]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Output shell hook code for integration
    Hook {
        /// Shell type (zsh, bash, or fish)
        shell: String,
    },
    /// Apply title based on rules
    Apply {
        /// Show verbose output
        #[arg(short, long)]
        verbose: bool,
    },
    /// Reset title to default
    Reset,
    /// Manage configuration
    Config {
        /// Open config file in $EDITOR
        #[arg(short, long)]
        edit: bool,
        /// Print config file path
        #[arg(short, long)]
        path: bool,
    },
    /// Show what title would be set and why
    Inspect,
    /// Directly set a terminal title
    Set {
        #[command(subcommand)]
        target: SetTarget,
    },
}

#[derive(Subcommand)]
enum SetTarget {
    /// Set window title (OSC 2)
    Window {
        /// The title to set
        value: String,
    },
    /// Set tab/icon name (OSC 1)
    Tab {
        /// The title to set
        value: String,
    },
    /// Set both window and tab title (OSC 0)
    Both {
        /// The title to set
        value: String,
    },
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::Hook { shell } => cmd_hook(&shell),
        Commands::Apply { verbose } => cmd_apply(verbose),
        Commands::Reset => cmd_reset(),
        Commands::Config { edit, path } => cmd_config(edit, path),
        Commands::Inspect => cmd_inspect(),
        Commands::Set { target } => cmd_set(target),
    }
}

/// Output shell hook code
fn cmd_hook(shell: &str) {
    match shell.to_lowercase().as_str() {
        "zsh" => {
            println!(
                r#"# termtitle shell integration
_termtitle_hook() {{
  termtitle apply
}}
autoload -Uz add-zsh-hook
add-zsh-hook chpwd _termtitle_hook
add-zsh-hook precmd _termtitle_hook
_termtitle_hook"#
            );
        }
        "bash" => {
            println!(
                r#"# termtitle shell integration
_termtitle_hook() {{
  termtitle apply
}}
PROMPT_COMMAND="_termtitle_hook${{PROMPT_COMMAND:+;$PROMPT_COMMAND}}"
_termtitle_hook"#
            );
        }
        "fish" => {
            println!(
                r#"# termtitle shell integration
function _termtitle_hook --on-variable PWD
  termtitle apply
end
_termtitle_hook"#
            );
        }
        _ => {
            eprintln!("Unsupported shell: {}. Supported shells: zsh, bash, fish", shell);
            std::process::exit(1);
        }
    }
}

/// Apply title based on rules
fn cmd_apply(verbose: bool) {
    let config = Config::load();
    let cwd = get_cwd();

    let result = rules::evaluate(&config, &cwd);

    // Generate OSC sequences for each target separately
    for (target, title) in &result.target_titles {
        print!("{}", osc::set_title(*target, title));
    }

    if verbose {
        eprintln!("First matched rule: {}, dir: {}", result.first_matched_rule, result.first_matched_dir);
        eprintln!("\nTargets set:");

        // Show each target with its title and source rule (when available)
        for (target, title) in &result.target_titles {
            #[cfg(debug_assertions)]
            {
                if let Some(source) = result.target_sources.get(target) {
                    eprintln!("  {:?}: \"{}\" (from rule: {})", target, title, source);
                } else {
                    eprintln!("  {:?}: \"{}\"", target, title);
                }
            }

            #[cfg(not(debug_assertions))]
            {
                eprintln!("  {:?}: \"{}\"", target, title);
            }
        }
    }
}

/// Reset title
fn cmd_reset() {
    let output = osc::reset_title(TitleTarget::Both);
    print!("{}", output);
}

/// Manage configuration
fn cmd_config(edit: bool, path: bool) {
    if path {
        if let Some(config_path) = Config::config_path() {
            println!("{}", config_path.display());
        }
        return;
    }

    if edit {
        // Create default config if missing
        match Config::create_default_if_missing() {
            Ok(true) => eprintln!("Created default config file"),
            Ok(false) => {}
            Err(e) => {
                eprintln!("Error creating config: {}", e);
                std::process::exit(1);
            }
        }

        // Open in editor
        if let Some(config_path) = Config::config_path() {
            let editor = env::var("EDITOR").unwrap_or_else(|_| "vim".to_string());
            let mut parts = editor.split_whitespace();
            let cmd = parts.next().unwrap_or("vim");
            let status = std::process::Command::new(cmd)
                .args(parts)
                .arg(&config_path)
                .status();

            match status {
                Ok(s) if s.success() => {}
                Ok(_) => std::process::exit(1),
                Err(e) => {
                    eprintln!("Error opening editor: {}", e);
                    std::process::exit(1);
                }
            }
        }
        return;
    }

    // Default: show config path and whether it exists
    if let Some(config_path) = Config::config_path() {
        let exists = config_path.exists();
        println!("Config path: {}", config_path.display());
        println!("Exists: {}", exists);
        if !exists {
            println!("\nRun 'termtitle config --edit' to create and edit the config file.");
        }
    }
}

/// Inspect rules and show debug output
fn cmd_inspect() {
    let config = Config::load();
    let cwd = get_cwd();

    println!("Current directory: {}", cwd.display());
    println!();

    let results = rules::inspect(&config, &cwd);
    let mut found_match = false;

    for result in &results {
        let status = if result.matched {
            if !found_match {
                found_match = true;
                "✓ MATCH"
            } else {
                "  (would match)"
            }
        } else {
            "  no match"
        };

        print!(
            "[{}] {} ({}): {}",
            result.index, result.rule_name, result.rule_type, status
        );

        if let Some(ref title) = result.title {
            print!(" -> \"{}\"", title);
        }
        if let Some(ref dir) = result.matched_dir {
            print!(" [in {}]", dir);
        }
        println!();

        // Show compound rule component details
        if let Some(ref components) = result.component_details {
            for component in components {
                let component_status = if component.matched { "✓" } else { "✗" };
                println!(
                    "    {} Component '{}': {}",
                    component_status,
                    component.name,
                    if component.matched { "matched" } else { "no match" }
                );
                if let Some(ref vars) = component.vars {
                    for (key, value) in vars {
                        println!("        {}.{} = \"{}\"", component.name, key, value);
                    }
                }
            }
        }
    }

    println!();

    // Show what would actually be set
    let eval_result = rules::evaluate(&config, &cwd);
    println!("Active Result:");
    println!("  First matched rule: {}", eval_result.first_matched_rule);
    println!("  First matched dir: {}", eval_result.first_matched_dir);

    // Show if this is a compound rule and which components matched
    if eval_result.is_compound() {
        let components = eval_result.get_matched_components();
        println!("  Compound rule components: {}", components.join(", "));
    }

    // Show template variables used
    let vars = eval_result.vars();
    if !vars.is_empty() {
        println!("  Template variables:");
        let mut sorted_vars: Vec<_> = vars.iter().collect();
        sorted_vars.sort_by_key(|(k, _)| *k);
        for (key, value) in sorted_vars {
            println!("    {} = \"{}\"", key, value);
        }
    }
    println!();

    println!("Title by Target:");
    for (target, title) in &eval_result.target_titles {
        print!("  {:?}: \"{}\"", target, title);

        #[cfg(debug_assertions)]
        if let Some(source) = eval_result.target_sources.get(target) {
            print!(" (from rule: {})", source);
        }
        println!();
    }

    // Show multi-target continuation behavior
    println!();
    println!("Evaluation Flow:");
    let mut satisfied_targets = std::collections::HashSet::new();
    for (idx, rule_config) in config.rules.iter().enumerate() {
        let rule_name = rule_config.name.clone()
            .or_else(|| rule_config.rule_type.clone())
            .unwrap_or_else(|| "unknown".to_string());
        let rule_targets = config.parse_targets(rule_config.targets.as_ref());

        // Find if this rule matched
        let matched = results.get(idx).map(|r| r.matched).unwrap_or(false);

        if matched {
            // Filter to unsatisfied targets
            let unsatisfied: Vec<_> = rule_targets.iter()
                .filter(|t| !is_target_satisfied(**t, &satisfied_targets))
                .collect();

            if unsatisfied.is_empty() {
                println!("  [{}] {}: matched but all targets already satisfied, skipped", idx, rule_name);
            } else {
                println!("  [{}] {}: matched, sets {:?}", idx, rule_name, unsatisfied);

                // Mark targets as satisfied
                for target in &rule_targets {
                    match target {
                        crate::osc::TitleTarget::Both => {
                            satisfied_targets.insert(crate::osc::TitleTarget::Both);
                            satisfied_targets.insert(crate::osc::TitleTarget::Window);
                            satisfied_targets.insert(crate::osc::TitleTarget::Tab);
                        }
                        _ => {
                            satisfied_targets.insert(*target);
                        }
                    }
                }

                // Check if all targets are now satisfied
                if all_targets_satisfied(&satisfied_targets) {
                    println!("  -> All targets satisfied, evaluation stops");
                    break;
                }
            }
        }
    }
}

// Helper functions for target satisfaction checking
fn is_target_satisfied(target: crate::osc::TitleTarget, satisfied: &std::collections::HashSet<crate::osc::TitleTarget>) -> bool {
    use crate::osc::TitleTarget;
    match target {
        TitleTarget::Both => {
            satisfied.contains(&TitleTarget::Both)
                || (satisfied.contains(&TitleTarget::Window) && satisfied.contains(&TitleTarget::Tab))
        }
        TitleTarget::Window => {
            satisfied.contains(&TitleTarget::Window) || satisfied.contains(&TitleTarget::Both)
        }
        TitleTarget::Tab => {
            satisfied.contains(&TitleTarget::Tab) || satisfied.contains(&TitleTarget::Both)
        }
    }
}

fn all_targets_satisfied(satisfied: &std::collections::HashSet<crate::osc::TitleTarget>) -> bool {
    use crate::osc::TitleTarget;
    // All targets are satisfied when we have window and tab covered
    satisfied.contains(&TitleTarget::Both)
        || (satisfied.contains(&TitleTarget::Window) && satisfied.contains(&TitleTarget::Tab))
}

/// Directly set a terminal title
fn cmd_set(target: SetTarget) {
    let (title_target, value) = match target {
        SetTarget::Window { value } => (TitleTarget::Window, value),
        SetTarget::Tab { value } => (TitleTarget::Tab, value),
        SetTarget::Both { value } => (TitleTarget::Both, value),
    };

    let output = osc::set_title(title_target, &value);
    print!("{}", output);
}

/// Get the current working directory
fn get_cwd() -> PathBuf {
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
