# termtitle

Automatically sets terminal window and tab titles based on configurable rules as
you cd between directories.

## Installation

```bash
cargo install termtitle
```

Or build from source:

```bash
cargo build --release
cp target/release/termtitle ~/.local/bin/  # or somewhere in your PATH
```

Add the shell hook to your shell config:

**Zsh** (`~/.zshrc`):

```zsh
eval "$(termtitle hook zsh)"
```

**Bash** (`~/.bashrc`):

```bash
eval "$(termtitle hook bash)"
```

**Fish** (`~/.config/fish/config.fish`):

```fish
termtitle hook fish | source
```

## Usage

termtitle uses a rule-based system to determine titles. Rules are evaluated in
order, and the first match wins. Each rule type detects specific conditions
(project files, git repos, environment variables) and provides template
variables for formatting the title.

> **Note:** termtitle uses OSC (Operating System Command) escape sequences for
> setting terminal titles. These work in most modern terminal emulators
> including iTerm2, Terminal.app, Windows Terminal, and others.

### Commands

```bash
termtitle hook <shell>    # Output shell hook (zsh, bash, or fish)
termtitle apply           # Apply title based on rules for current directory
termtitle reset           # Reset title to default
termtitle inspect         # Show what title would be set and why
termtitle set <target> <title>  # Directly set a terminal title
termtitle config          # Show current configuration
termtitle config --edit   # Open config file in $EDITOR
termtitle config --path   # Print config file path
```

## How It Works

1. Shell hook calls `termtitle apply` on every directory change
2. `apply` evaluates rules in config order, first match wins
3. Matching rule provides template variables (name, branch, etc.)
4. Template is rendered and emitted as OSC escape sequences

## Configuration

Configuration is stored at `~/.config/termtitle/config.toml`:

```toml
# Timeout for shell_command rules (milliseconds)
shell_timeout_ms = 500

# Title when no rules match
fallback_title = "{dir}"

# Default targets when rule doesn't specify
# Options: "window", "tab", "both"
default_targets = ["both"]

# Rules are evaluated in order, first match wins

# Node.js projects (type inferred from .json extension)
[[rules]]
filename = "package.json"
path = "name"
# search = "up" is the default, searches parent directories

# Rust projects (type inferred from .toml extension)
[[rules]]
filename = "Cargo.toml"
path = "package.name"

[[rules]]
type = "git_repo"
template = "{repo}:{branch}"

[[rules]]
type = "directory_name"
search = "current"  # only check current directory
```

Edit the config:

```bash
termtitle config --edit
```

## Rule Types

### Structured Files (JSON/TOML)

Read values from JSON or TOML files. The `type` can be omitted when it can be
inferred from the filename extension (`.json` → `"json"`, `.toml` → `"toml"`):

```toml
# Node.js projects (type inferred from .json extension)
[[rules]]
filename = "package.json"
path = "name"
template = "{value}"  # Variables: {value}, {name} (alias)

# Rust projects (type inferred from .toml extension)
[[rules]]
filename = "Cargo.toml"
path = "package.name"
template = "{value}"

# React Native app display name
[[rules]]
filename = "app.json"
path = "displayName"
template = "{value}"

# Python projects
[[rules]]
filename = "pyproject.toml"
path = "project.name"
template = "{value}"

# Explicit type (optional when extension matches)
[[rules]]
type = "json"
filename = "custom-config.json"
path = "app.title"
```

The `search` option controls where to look for files:
- `search = "up"` (default) — search current directory and all parent directories
- `search = "current"` — only check the current directory

### Git Repository

Detect git repos and extract repo name and branch:

```toml
[[rules]]
type = "git_repo"
include_branch = true  # default
template = "{repo}:{branch}"  # Variables: {repo}, {branch}
```

### Directory Name

Use the current directory name as the title:

```toml
[[rules]]
type = "directory_name"
search = "current"
template = "{dir}"  # Variables: {dir}
```

### File Exists

Match when a specific file exists, optionally reading its content:

```toml
[[rules]]
type = "file_exists"
filename = ".termtitle"
use_content = true  # Read first line into {content}
template = "{content}"  # Variables: {dir}, {filename}, {content}
```

### Environment Variable

Use environment variable values:

```toml
[[rules]]
type = "env_var"
env_name = "PROJECT_NAME"
template = "{value}"  # Variables: {value}
```

### Shell Command

Run a shell command and use its output:

```toml
[[rules]]
type = "shell_command"
command = "basename $(pwd)"
timeout_ms = 200  # Override global timeout
template = "{value}"  # Variables: {value}
```

## Advanced Features

### Title Targets

termtitle can set different terminal title elements:

| Target | Description | OSC Code |
|--------|-------------|----------|
| `window` | Window title | OSC 2 |
| `tab` | Tab/icon name | OSC 1 |
| `both` | Both window and tab | OSC 0 |

Specify targets per rule:

```toml
[[rules]]
filename = "package.json"
path = "name"
template = "{name}"
targets = ["tab"]  # Only set tab title
```

### Multi-Target Continuation

Rules continue evaluating until all targets are satisfied. This lets you set
different titles for different targets:

```toml
# Concise name in tab
[[rules]]
filename = "package.json"
path = "name"
template = "{name}"
targets = ["tab"]

# Detailed context in window
[[rules]]
type = "git_repo"
template = "{repo}:{branch}"
targets = ["window"]
```

### Compound Rules

Combine multiple providers into a single title:

```toml
[[rules]]
type = "compound"
name = "project-with-branch"
template = "{pkg.value} [{git.branch}]"
require_all = false  # Allow partial matches

  [rules.components.pkg]
  filename = "package.json"
  path = "name"

  [rules.components.git]
  type = "git_repo"
  include_branch = true
```

Component variables are namespaced: `{componentname.variable}`. With
`require_all = false`, missing components result in empty strings. With
`require_all = true`, the entire rule is skipped if any component fails.

### Custom Project Markers

For projects without standard manifests, create a `.termtitle` marker file:

```bash
echo "my-project" > ~/Code/my-project/.termtitle
```

Then configure a rule to read it:

```toml
[[rules]]
type = "file_exists"
filename = ".termtitle"
use_content = true
template = "{content}"
```

### Inspect Current Directory

The `inspect` command shows what title would be set and why:

```bash
termtitle inspect
```

Output shows the matched rule, resolved variables, and final title for each
target.

## License

MIT
