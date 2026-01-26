# termtitle

Intelligently sets terminal window/tab/session titles based on configurable rules.

## Features

- **Automatic title updates** — Shell integration updates your terminal title as you navigate directories
- **Smart project detection** — Recognizes Node.js (`package.json`), Rust (`Cargo.toml`), and Git projects
- **Flexible rules** — Configurable rule system with first-match-wins semantics
- **Multiple targets** — Set window titles, tab names, or iTerm2 session names independently
- **Template support** — Customize title format with variables like `{name}`, `{repo}`, `{branch}`, `{dir}`

## Installation

Build from source:

```bash
cargo build --release
cp target/release/termtitle ~/.local/bin/
```

## Shell Integration

Add one of the following to your shell configuration:

### Zsh (~/.zshrc)

```zsh
eval "$(termtitle hook zsh)"
```

### Bash (~/.bashrc)

```bash
eval "$(termtitle hook bash)"
```

### Fish (~/.config/fish/config.fish)

```fish
termtitle hook fish | source
```

## Usage

```
termtitle <COMMAND>

Commands:
  hook     Output shell hook code for integration
  apply    Apply title based on rules
  reset    Reset title to default
  config   Manage configuration
  inspect  Show what title would be set and why
  set      Directly set a terminal title
```

### Examples

```bash
# See what title would be set for current directory
termtitle inspect

# Manually set a window title
termtitle set window "My Title"

# Set iTerm2 session name
termtitle set session "dev-server"

# Open config in your editor
termtitle config --edit

# Show config file path
termtitle config --path
```

## Configuration

Configuration is stored at `~/.config/termtitle/config.toml`. Run `termtitle config --edit` to create and edit it.

### Example Configuration

```toml
# Timeout for shell_command rules (milliseconds)
shell_timeout_ms = 500

# Title when no rules match (supports template variables)
fallback_title = "{dir}"

# Default targets when rule doesn't specify
# Options: "window", "tab", "both", "session"
default_targets = ["both"]

# Rules are evaluated in order, first match wins

[[rules]]
type = "package_json"
scope = "ancestors"
name = "package.json"

[[rules]]
type = "cargo_toml"
scope = "ancestors"
name = "Cargo.toml"

[[rules]]
type = "git_repo"
template = "{repo}:{branch}"
name = "git repo"

[[rules]]
type = "directory_name"
scope = "current"
name = "directory"
```

## Rule Types

### `package_json`

Extracts the project name from `package.json`.

```toml
[[rules]]
type = "package_json"
scope = "ancestors"  # Search current dir and parents
field = "name"       # Field to extract (default: "name")
template = "{name}"  # Optional custom template
```

### `cargo_toml`

Extracts the project name from `Cargo.toml`.

```toml
[[rules]]
type = "cargo_toml"
scope = "ancestors"
field = "name"       # Field to extract (default: "name")
template = "{name}"
```

### `git_repo`

Detects Git repositories and extracts repo name and branch.

```toml
[[rules]]
type = "git_repo"
include_branch = true      # Include branch in variables (default: true)
template = "{repo}:{branch}"
```

### `directory_name`

Uses the current directory name.

```toml
[[rules]]
type = "directory_name"
scope = "current"
template = "{dir}"
```

### `file_exists`

Matches if a specific file exists. Optionally uses file content as the title.

```toml
[[rules]]
type = "file_exists"
filename = ".termtitle"
use_content = true   # Use file content as title value
scope = "ancestors"
```

### `shell_command`

Runs a shell command and uses its output.

```toml
[[rules]]
type = "shell_command"
command = "basename $(pwd)"
timeout_ms = 200     # Override global timeout
template = "{value}"
```

### `env_var`

Uses an environment variable value.

```toml
[[rules]]
type = "env_var"
env_name = "PROJECT_NAME"
template = "{value}"
```

## Rule Options

| Option | Description |
|--------|-------------|
| `type` | Rule type (required) |
| `name` | Display name for `inspect` command |
| `scope` | Search scope: `"current"` or `"ancestors"` |
| `template` | Output template with `{variable}` placeholders |
| `targets` | Override default targets: `["window"]`, `["tab"]`, `["both"]`, `["session"]` |

## Title Targets

| Target | Description | OSC Code |
|--------|-------------|----------|
| `window` | Window title | OSC 2 |
| `tab` | Tab/icon name | OSC 1 |
| `both` | Both window and tab | OSC 0 |
| `session` | iTerm2 session name | iTerm2 proprietary |

## Template Variables

| Variable | Description |
|----------|-------------|
| `{name}` | Project name (from package.json/Cargo.toml) |
| `{repo}` | Git repository name |
| `{branch}` | Git branch name |
| `{dir}` | Current directory name |
| `{value}` | Output from shell_command or env_var |

## License

MIT
