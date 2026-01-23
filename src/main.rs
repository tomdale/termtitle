//! termtitle - Intelligently sets terminal window/tab/session titles based on configurable rules.

mod config;
mod osc;
mod providers;
mod rules;
mod state;
mod template;

use clap::{Parser, Subcommand};
use std::env;
use std::path::PathBuf;

use config::Config;
use osc::{set_titles, TitleTarget};
use state::State;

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
        /// Shell type (currently only zsh is supported)
        shell: String,
    },
    /// Apply title based on rules
    Apply {
        /// Show verbose output
        #[arg(short, long)]
        verbose: bool,
        /// Force update even if cached
        #[arg(short, long)]
        force: bool,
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
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::Hook { shell } => cmd_hook(&shell),
        Commands::Apply { verbose, force } => cmd_apply(verbose, force),
        Commands::Reset => cmd_reset(),
        Commands::Config { edit, path } => cmd_config(edit, path),
        Commands::Inspect => cmd_inspect(),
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
fn cmd_apply(verbose: bool, force: bool) {
    let config = Config::load();
    let cwd = get_cwd();

    let result = rules::evaluate(&config, &cwd);

    // Check cache unless forced
    if !force {
        if let Some(cached) = State::load() {
            if cached.matches(&cwd.to_string_lossy(), &result.title) {
                if verbose {
                    eprintln!("Title unchanged (cached): {}", result.title);
                }
                return;
            }
        }
    }

    // Set the title
    let output = set_titles(&result.targets, &result.title);
    print!("{}", output);

    // Save state
    let state = State {
        cwd: cwd.to_string_lossy().to_string(),
        title: result.title.clone(),
        content_hash: None,
    };
    let _ = state.save();

    if verbose {
        eprintln!(
            "Set title: \"{}\" (rule: {}, dir: {})",
            result.title, result.matched_rule, result.matched_dir
        );
    }
}

/// Reset title
fn cmd_reset() {
    // Reset both window and tab
    let output = osc::reset_title(TitleTarget::Both);
    print!("{}", output);

    // Clear cached state
    let _ = State::clear();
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
            let status = std::process::Command::new(&editor)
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
    }

    println!();

    // Show what would actually be set
    let eval_result = rules::evaluate(&config, &cwd);
    println!("Would set title: \"{}\"", eval_result.title);
    println!(
        "Targets: {:?}",
        eval_result
            .targets
            .iter()
            .map(|t| format!("{:?}", t))
            .collect::<Vec<_>>()
    );
}

/// Get the current working directory
fn get_cwd() -> PathBuf {
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
