//! AST-based template parsing with advanced features.
//!
//! This module provides an AST-based template parser that supports:
//! - Conditional segments: `{ segment }` - hidden if any variable is missing
//! - Fallback values: `{var:fallback}` - default when variable is missing
//! - Format modifiers: `{var|modifier:arg}` - transform variable values
//!
//! The parser builds an AST that enables graceful degradation when variables
//! are missing, allowing templates to adapt to partial data availability.

use std::collections::HashMap;
use std::path::Path;

/// A node in the template AST.
#[derive(Debug, Clone, PartialEq)]
pub enum TemplateNode {
    /// A literal string that is always included in the output.
    Literal(String),

    /// A variable reference with optional fallback and modifiers.
    Variable {
        name: String,
        fallback: Option<String>,
        modifiers: Vec<Modifier>,
    },

    /// A conditional segment that is hidden if any variable within it is missing.
    /// The segment is surrounded by `{ }` in the template.
    ConditionalSegment {
        nodes: Vec<TemplateNode>,
    },
}

/// Format modifiers that transform variable values.
#[derive(Debug, Clone, PartialEq)]
pub enum Modifier {
    /// Truncate to N characters with ellipsis.
    Truncate(usize),

    /// Convert to uppercase.
    Upper,

    /// Convert to lowercase.
    Lower,

    /// Convert to title case (capitalize first letter of each word).
    Title,

    /// Map values to icons using a lookup table.
    /// Example: `{status|icon:ok=✓,warn=⚠,fail=✗}`
    IconMap(HashMap<String, String>),

    /// Add a prefix to the value.
    Prefix(String),

    /// Add a suffix to the value.
    Suffix(String),

    // === Path modifiers ===

    /// Get the final component of a path (file or directory name).
    /// Example: `/home/user/project` → `project`
    Basename,

    /// Get the parent directory path.
    /// Example: `/home/user/project` → `/home/user`
    Dirname,

    /// Get the file extension without the leading dot.
    /// Example: `main.rs` → `rs`
    Extension,

    /// Get the file name without the extension.
    /// Example: `main.rs` → `main`
    Stem,

    /// Get an ancestor directory at a specific depth.
    /// Depth 1 = parent, depth 2 = grandparent, etc.
    /// Returns the basename of the ancestor.
    /// Example: `/home/user/project/src` with depth 2 → `user`
    Parent(usize),
}

/// Parse a template string into an AST.
///
/// Syntax:
/// - `{name}` - variable reference
/// - `{name:fallback}` - variable with fallback value
/// - `{name|modifier:arg}` - variable with modifier
/// - `{ segment }` - conditional segment (hidden if any variable missing)
///
/// # Examples
///
/// ```
/// use termtitle::template_ast::parse_template;
///
/// let nodes = parse_template("{name}{ • {version}}");
/// // Creates: [Variable("name"), ConditionalSegment([Literal(" • "), Variable("version")])]
/// ```
pub fn parse_template(template: &str) -> Vec<TemplateNode> {
    let mut nodes = Vec::new();
    let mut chars = template.chars().peekable();
    let mut literal = String::new();

    while let Some(c) = chars.next() {
        if c == '{' {
            // Check if this is a conditional segment: "{ "
            if chars.peek() == Some(&' ') {
                // Save any accumulated literal
                if !literal.is_empty() {
                    nodes.push(TemplateNode::Literal(literal.clone()));
                    literal.clear();
                }

                // Don't consume the space - it's part of the segment content
                // Just parse everything until the closing brace
                let segment_content = consume_until_closing_brace(&mut chars);
                let segment_nodes = parse_template(&segment_content);
                nodes.push(TemplateNode::ConditionalSegment {
                    nodes: segment_nodes,
                });
            } else {
                // Regular variable: {name}, {name:fallback}, or {name|modifier}
                // Save any accumulated literal
                if !literal.is_empty() {
                    nodes.push(TemplateNode::Literal(literal.clone()));
                    literal.clear();
                }

                let var_content = consume_until_closing_brace(&mut chars);
                if !var_content.is_empty() {
                    nodes.push(parse_variable(&var_content));
                }
            }
        } else {
            literal.push(c);
        }
    }

    // Save any remaining literal
    if !literal.is_empty() {
        nodes.push(TemplateNode::Literal(literal));
    }

    nodes
}

/// Parse a variable reference with optional fallback and modifiers.
/// Input format: "name", "name:fallback", "name|modifier:arg", or "name:fallback|modifier:arg"
fn parse_variable(content: &str) -> TemplateNode {
    // Split on first '|' to separate name[:fallback] from modifiers
    let parts: Vec<&str> = content.splitn(2, '|').collect();

    // Parse name and fallback from first part
    let name_fallback: Vec<&str> = parts[0].splitn(2, ':').collect();
    let name = name_fallback[0].to_string();
    let fallback = if name_fallback.len() > 1 {
        Some(name_fallback[1].to_string())
    } else {
        None
    };

    // Parse modifiers from second part (if present)
    let modifiers = if parts.len() > 1 {
        parse_modifiers(parts[1])
    } else {
        Vec::new()
    };

    TemplateNode::Variable {
        name,
        fallback,
        modifiers,
    }
}

/// Parse modifier chain from string.
/// Input format: "modifier1:arg1|modifier2:arg2|..."
fn parse_modifiers(modifier_str: &str) -> Vec<Modifier> {
    modifier_str
        .split('|')
        .filter_map(|m| parse_single_modifier(m.trim()))
        .collect()
}

/// Parse a single modifier with optional argument.
/// Format: "modifier" or "modifier:arg"
fn parse_single_modifier(modifier: &str) -> Option<Modifier> {
    let parts: Vec<&str> = modifier.splitn(2, ':').collect();
    let name = parts[0];
    let arg = parts.get(1).copied();

    match name {
        "truncate" => {
            let len = arg.and_then(|a| a.parse::<usize>().ok())?;
            Some(Modifier::Truncate(len))
        }
        "upper" => Some(Modifier::Upper),
        "lower" => Some(Modifier::Lower),
        "title" => Some(Modifier::Title),
        "icon" => {
            let map = parse_icon_map(arg?)?;
            Some(Modifier::IconMap(map))
        }
        "prefix" => {
            let prefix = arg?.to_string();
            Some(Modifier::Prefix(prefix))
        }
        "suffix" => {
            let suffix = arg?.to_string();
            Some(Modifier::Suffix(suffix))
        }
        // Path modifiers
        "basename" => Some(Modifier::Basename),
        "dirname" => Some(Modifier::Dirname),
        "ext" | "extension" => Some(Modifier::Extension),
        "stem" => Some(Modifier::Stem),
        "parent" => {
            let depth = arg.and_then(|a| a.parse::<usize>().ok()).unwrap_or(1);
            Some(Modifier::Parent(depth))
        }
        _ => None,
    }
}

/// Parse icon map from string.
/// Format: "key1=value1,key2=value2,..."
/// Special syntax: "*=value" for wildcard matching (stored as key "*")
fn parse_icon_map(map_str: &str) -> Option<HashMap<String, String>> {
    let mut map = HashMap::new();

    for pair in map_str.split(',') {
        let parts: Vec<&str> = pair.splitn(2, '=').collect();
        if parts.len() == 2 {
            let key = parts[0].trim();
            let value = parts[1].trim();

            // Check if this is a wildcard entry (*=)
            if key == "*" {
                map.insert("*".to_string(), value.to_string());
            } else {
                map.insert(key.to_string(), value.to_string());
            }
        } else {
            return None;
        }
    }

    if map.is_empty() {
        None
    } else {
        Some(map)
    }
}

/// Consume characters until closing brace, handling nested braces.
fn consume_until_closing_brace(chars: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut content = String::new();
    let mut depth = 1;

    for c in chars.by_ref() {
        if c == '{' {
            depth += 1;
            content.push(c);
        } else if c == '}' {
            depth -= 1;
            if depth == 0 {
                break;
            }
            content.push(c);
        } else {
            content.push(c);
        }
    }

    content
}

/// Extract variable names that are required (outside conditional segments).
///
/// Variables inside conditional segments are considered optional - the segment
/// hides itself if they're missing. Variables outside conditional segments are
/// required - if missing, they produce empty strings in the output.
///
/// This is useful for determining which paths MUST exist for a rule to match.
///
/// # Examples
///
/// ```
/// use termtitle::template_ast::{parse_template, extract_required_variables};
///
/// // {name} is required, {version} is optional (inside conditional segment)
/// let nodes = parse_template("{name}{ • v{version}}");
/// let required = extract_required_variables(&nodes);
/// assert_eq!(required, vec!["name".to_string()]);
/// ```
pub fn extract_required_variables(nodes: &[TemplateNode]) -> Vec<String> {
    let mut required = Vec::new();

    for node in nodes {
        match node {
            TemplateNode::Literal(_) => {}
            TemplateNode::Variable { name, .. } => {
                // Variables at the top level are required
                if !required.contains(name) {
                    required.push(name.clone());
                }
            }
            TemplateNode::ConditionalSegment { .. } => {
                // Don't recurse into conditional segments - those variables are optional
            }
        }
    }

    required
}

/// Extract all variable names from a template (both required and optional).
///
/// This extracts every variable reference, including those inside conditional segments.
///
/// # Examples
///
/// ```
/// use termtitle::template_ast::{parse_template, extract_all_variables};
///
/// let nodes = parse_template("{name}{ • v{version}}");
/// let all_vars = extract_all_variables(&nodes);
/// assert!(all_vars.contains(&"name".to_string()));
/// assert!(all_vars.contains(&"version".to_string()));
/// ```
pub fn extract_all_variables(nodes: &[TemplateNode]) -> Vec<String> {
    let mut vars = Vec::new();
    extract_all_variables_recursive(nodes, &mut vars);
    vars
}

/// Extract all path variables (containing dots) from a template.
///
/// This is the AST-based replacement for the legacy `extract_path_placeholders`.
/// It correctly handles modifiers, fallbacks, and conditional segments.
///
/// # Examples
///
/// ```
/// use termtitle::template_ast::{parse_template, extract_path_variables};
///
/// // Correctly extracts variables even with modifiers
/// let nodes = parse_template("{package.name|truncate:20} v{package.version}");
/// let paths = extract_path_variables(&nodes);
/// assert!(paths.contains(&"package.name".to_string()));
/// assert!(paths.contains(&"package.version".to_string()));
///
/// // Simple variables without dots are excluded
/// let nodes = parse_template("{name} - {package.name}");
/// let paths = extract_path_variables(&nodes);
/// assert_eq!(paths, vec!["package.name".to_string()]);
/// ```
pub fn extract_path_variables(nodes: &[TemplateNode]) -> Vec<String> {
    extract_all_variables(nodes)
        .into_iter()
        .filter(|v| v.contains('.'))
        .collect()
}

fn extract_all_variables_recursive(nodes: &[TemplateNode], vars: &mut Vec<String>) {
    for node in nodes {
        match node {
            TemplateNode::Literal(_) => {}
            TemplateNode::Variable { name, .. } => {
                if !vars.contains(name) {
                    vars.push(name.clone());
                }
            }
            TemplateNode::ConditionalSegment { nodes: inner } => {
                extract_all_variables_recursive(inner, vars);
            }
        }
    }
}

/// Interpolate an AST with variable values.
///
/// This function evaluates the AST nodes with the provided variables:
/// - Literals are included as-is
/// - Variables use their value, fallback, or empty string
/// - Conditional segments are hidden if any variable within is missing
/// - Modifiers are applied to variable values
///
/// # Examples
///
/// ```
/// use std::collections::HashMap;
/// use termtitle::template_ast::{parse_template, interpolate_ast};
///
/// let nodes = parse_template("{name}{ • {version}}");
/// let mut vars = HashMap::new();
/// vars.insert("name".to_string(), "myapp".to_string());
/// vars.insert("version".to_string(), "1.0.0".to_string());
///
/// assert_eq!(interpolate_ast(&nodes, &vars), "myapp • 1.0.0");
/// ```
pub fn interpolate_ast(nodes: &[TemplateNode], vars: &HashMap<String, String>) -> String {
    nodes
        .iter()
        .filter_map(|node| interpolate_node(node, vars))
        .collect::<Vec<String>>()
        .join("")
}

/// Interpolate a single AST node.
/// Returns None if the node should be hidden (e.g., conditional segment with missing vars).
fn interpolate_node(node: &TemplateNode, vars: &HashMap<String, String>) -> Option<String> {
    match node {
        TemplateNode::Literal(s) => Some(s.clone()),

        TemplateNode::Variable { name, fallback, modifiers } => {
            let value = vars.get(name)
                .cloned()
                .or_else(|| fallback.clone())
                .unwrap_or_default();

            let transformed = apply_modifiers(&value, modifiers);
            Some(transformed)
        }

        TemplateNode::ConditionalSegment { nodes } => {
            // Check if all variables in the segment are available
            if segment_has_all_vars(nodes, vars) {
                let result = interpolate_ast(nodes, vars);
                // Hide the segment if the evaluated result is empty or whitespace-only
                if result.trim().is_empty() {
                    None
                } else {
                    Some(result)
                }
            } else {
                None
            }
        }
    }
}

/// Check if all variables in a segment have values (or fallbacks).
/// Nested conditional segments are allowed to fail (they hide themselves).
fn segment_has_all_vars(nodes: &[TemplateNode], vars: &HashMap<String, String>) -> bool {
    for node in nodes {
        match node {
            TemplateNode::Literal(_) => {}
            TemplateNode::Variable { name, fallback, .. } => {
                if !vars.contains_key(name) && fallback.is_none() {
                    return false;
                }
            }
            TemplateNode::ConditionalSegment { .. } => {
                // Nested conditional segments can fail independently
                // Don't check their variables here
            }
        }
    }
    true
}

/// Apply a chain of modifiers to a value.
fn apply_modifiers(value: &str, modifiers: &[Modifier]) -> String {
    let mut result = value.to_string();

    for modifier in modifiers {
        result = apply_modifier(&result, modifier);
    }

    result
}

/// Apply a single modifier to a value.
fn apply_modifier(value: &str, modifier: &Modifier) -> String {
    match modifier {
        Modifier::Truncate(len) => {
            if value.chars().count() > *len {
                let truncated: String = value.chars().take(len.saturating_sub(1)).collect();
                format!("{}…", truncated)
            } else {
                value.to_string()
            }
        }
        Modifier::Upper => value.to_uppercase(),
        Modifier::Lower => value.to_lowercase(),
        Modifier::Title => {
            let mut result = String::new();
            let mut capitalize_next = true;

            for c in value.chars() {
                if c.is_whitespace() {
                    result.push(c);
                    capitalize_next = true;
                } else if capitalize_next {
                    result.extend(c.to_uppercase());
                    capitalize_next = false;
                } else {
                    result.extend(c.to_lowercase());
                }
            }

            result
        }
        Modifier::IconMap(map) => {
            // Try exact match first
            if let Some(icon) = map.get(value) {
                return icon.clone();
            }

            // Then try wildcard if value is non-empty and non-zero
            if !value.is_empty() && value != "0" {
                if let Some(wildcard_icon) = map.get("*") {
                    return wildcard_icon.clone();
                }
            }

            // Fall back to original value
            value.to_string()
        }
        Modifier::Prefix(prefix) => format!("{}{}", prefix, value),
        Modifier::Suffix(suffix) => format!("{}{}", value, suffix),

        // Path modifiers
        Modifier::Basename => {
            Path::new(value)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(value)
                .to_string()
        }
        Modifier::Dirname => {
            Path::new(value)
                .parent()
                .and_then(|p| p.to_str())
                .unwrap_or("")
                .to_string()
        }
        Modifier::Extension => {
            Path::new(value)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string()
        }
        Modifier::Stem => {
            Path::new(value)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(value)
                .to_string()
        }
        Modifier::Parent(depth) => {
            let path = Path::new(value);
            let mut current = path;
            for _ in 0..*depth {
                current = match current.parent() {
                    Some(p) => p,
                    None => return String::new(),
                };
            }
            current
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_literal() {
        let nodes = parse_template("hello world");
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0], TemplateNode::Literal("hello world".to_string()));
    }

    #[test]
    fn test_parse_simple_variable() {
        let nodes = parse_template("{name}");
        assert_eq!(nodes.len(), 1);
        match &nodes[0] {
            TemplateNode::Variable { name, fallback, modifiers } => {
                assert_eq!(name, "name");
                assert_eq!(fallback, &None);
                assert!(modifiers.is_empty());
            }
            _ => panic!("Expected Variable node"),
        }
    }

    #[test]
    fn test_parse_variable_with_fallback() {
        let nodes = parse_template("{env:production}");
        assert_eq!(nodes.len(), 1);
        match &nodes[0] {
            TemplateNode::Variable { name, fallback, modifiers } => {
                assert_eq!(name, "env");
                assert_eq!(fallback, &Some("production".to_string()));
                assert!(modifiers.is_empty());
            }
            _ => panic!("Expected Variable node"),
        }
    }

    #[test]
    fn test_parse_variable_with_modifier() {
        let nodes = parse_template("{name|upper}");
        assert_eq!(nodes.len(), 1);
        match &nodes[0] {
            TemplateNode::Variable { name, fallback: _, modifiers } => {
                assert_eq!(name, "name");
                assert_eq!(modifiers, &vec![Modifier::Upper]);
            }
            _ => panic!("Expected Variable node"),
        }
    }

    #[test]
    fn test_parse_variable_with_truncate() {
        let nodes = parse_template("{name|truncate:20}");
        assert_eq!(nodes.len(), 1);
        match &nodes[0] {
            TemplateNode::Variable { name, fallback: _, modifiers } => {
                assert_eq!(name, "name");
                assert_eq!(modifiers, &vec![Modifier::Truncate(20)]);
            }
            _ => panic!("Expected Variable node"),
        }
    }

    #[test]
    fn test_parse_conditional_segment() {
        let nodes = parse_template("{ • {version}}");
        assert_eq!(nodes.len(), 1);
        match &nodes[0] {
            TemplateNode::ConditionalSegment { nodes } => {
                assert_eq!(nodes.len(), 2);
                assert_eq!(nodes[0], TemplateNode::Literal(" • ".to_string()));
            }
            _ => panic!("Expected ConditionalSegment node"),
        }
    }

    #[test]
    fn test_parse_mixed_template() {
        let nodes = parse_template("{name}{ • {version}}");
        assert_eq!(nodes.len(), 2);

        match &nodes[0] {
            TemplateNode::Variable { name, .. } => assert_eq!(name, "name"),
            _ => panic!("Expected Variable node"),
        }

        match &nodes[1] {
            TemplateNode::ConditionalSegment { .. } => {}
            _ => panic!("Expected ConditionalSegment node"),
        }
    }

    #[test]
    fn test_interpolate_simple() {
        let nodes = parse_template("{name}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "myapp".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myapp");
    }

    #[test]
    fn test_interpolate_with_fallback() {
        let nodes = parse_template("{missing:default}");
        let vars = HashMap::new();

        assert_eq!(interpolate_ast(&nodes, &vars), "default");
    }

    #[test]
    fn test_interpolate_conditional_segment_all_present() {
        let nodes = parse_template("{name}{ • {version}}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "myapp".to_string());
        vars.insert("version".to_string(), "1.0.0".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myapp • 1.0.0");
    }

    #[test]
    fn test_interpolate_conditional_segment_missing_var() {
        let nodes = parse_template("{name}{ • {version}}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "myapp".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myapp");
    }

    #[test]
    fn test_modifier_upper() {
        let nodes = parse_template("{name|upper}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "myapp".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "MYAPP");
    }

    #[test]
    fn test_modifier_lower() {
        let nodes = parse_template("{name|lower}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "MyApp".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myapp");
    }

    #[test]
    fn test_modifier_title() {
        let nodes = parse_template("{name|title}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "my great app".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "My Great App");
    }

    #[test]
    fn test_modifier_truncate() {
        let nodes = parse_template("{name|truncate:5}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "verylongname".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "very…");
    }

    #[test]
    fn test_modifier_truncate_no_op() {
        let nodes = parse_template("{name|truncate:10}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "short".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "short");
    }

    #[test]
    fn test_modifier_icon_map() {
        let nodes = parse_template("{status|icon:ok=✓,warn=⚠,fail=✗}");
        let mut vars = HashMap::new();
        vars.insert("status".to_string(), "ok".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "✓");
    }

    #[test]
    fn test_modifier_icon_map_fallback() {
        let nodes = parse_template("{status|icon:ok=✓,warn=⚠}");
        let mut vars = HashMap::new();
        vars.insert("status".to_string(), "unknown".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "unknown");
    }

    #[test]
    fn test_modifier_icon_map_wildcard() {
        // Test wildcard matching with *= syntax
        let nodes = parse_template("{status|icon:ok=✓,warn=⚠,*=?}");
        let mut vars = HashMap::new();
        vars.insert("status".to_string(), "unknown".to_string());

        // Should use wildcard match
        assert_eq!(interpolate_ast(&nodes, &vars), "?");
    }

    #[test]
    fn test_modifier_icon_map_wildcard_with_exact_match() {
        // Exact match should take precedence over wildcard
        let nodes = parse_template("{status|icon:ok=✓,warn=⚠,*=?}");
        let mut vars = HashMap::new();
        vars.insert("status".to_string(), "ok".to_string());

        // Should use exact match, not wildcard
        assert_eq!(interpolate_ast(&nodes, &vars), "✓");
    }

    #[test]
    fn test_modifier_icon_map_wildcard_empty_value() {
        // Empty value should NOT use wildcard, should return original empty string
        let nodes = parse_template("{status|icon:ok=✓,warn=⚠,*=?}");
        let mut vars = HashMap::new();
        vars.insert("status".to_string(), "".to_string());

        // Should return empty string, not wildcard
        assert_eq!(interpolate_ast(&nodes, &vars), "");
    }

    #[test]
    fn test_modifier_icon_map_wildcard_zero_value() {
        // "0" value should NOT use wildcard, should return original "0"
        let nodes = parse_template("{status|icon:ok=✓,warn=⚠,*=?}");
        let mut vars = HashMap::new();
        vars.insert("status".to_string(), "0".to_string());

        // Should return "0", not wildcard
        assert_eq!(interpolate_ast(&nodes, &vars), "0");
    }

    #[test]
    fn test_modifier_icon_map_wildcard_nonempty_nonzero() {
        // Non-empty, non-zero value should use wildcard
        let nodes = parse_template("{status|icon:ok=✓,warn=⚠,*=?}");
        let mut vars = HashMap::new();
        vars.insert("status".to_string(), "unknown".to_string());

        // Should use wildcard
        assert_eq!(interpolate_ast(&nodes, &vars), "?");
    }

    #[test]
    fn test_modifier_prefix() {
        let nodes = parse_template("{branch|prefix:[}");
        let mut vars = HashMap::new();
        vars.insert("branch".to_string(), "main".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "[main");
    }

    #[test]
    fn test_modifier_suffix() {
        let nodes = parse_template("{branch|suffix:]}");
        let mut vars = HashMap::new();
        vars.insert("branch".to_string(), "main".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "main]");
    }

    #[test]
    fn test_modifier_chain() {
        let nodes = parse_template("{name|lower|truncate:5}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "VERYLONGNAME".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "very…");
    }

    #[test]
    fn test_complex_template() {
        let nodes = parse_template("{pkg.name}{ [{git.branch}]}{ • v{pkg.version}}");
        let mut vars = HashMap::new();
        vars.insert("pkg.name".to_string(), "myapp".to_string());
        vars.insert("git.branch".to_string(), "main".to_string());
        vars.insert("pkg.version".to_string(), "1.0.0".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myapp [main] • v1.0.0");
    }

    #[test]
    fn test_complex_template_partial() {
        let nodes = parse_template("{pkg.name}{ [{git.branch}]}{ • v{pkg.version}}");
        let mut vars = HashMap::new();
        vars.insert("pkg.name".to_string(), "myapp".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myapp");
    }

    #[test]
    fn test_nested_conditional_segments() {
        let nodes = parse_template("{name}{ • {version}{ ({env})}}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "myapp".to_string());
        vars.insert("version".to_string(), "1.0.0".to_string());
        vars.insert("env".to_string(), "prod".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myapp • 1.0.0 (prod)");
    }

    #[test]
    fn test_nested_conditional_segments_partial() {
        let nodes = parse_template("{name}{ • {version}{ ({env})}}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "myapp".to_string());
        vars.insert("version".to_string(), "1.0.0".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myapp • 1.0.0");
    }

    #[test]
    fn test_empty_variable() {
        let nodes = parse_template("{name}");
        let vars = HashMap::new();

        assert_eq!(interpolate_ast(&nodes, &vars), "");
    }

    #[test]
    fn test_variable_with_dots() {
        let nodes = parse_template("{package.name}");
        let mut vars = HashMap::new();
        vars.insert("package.name".to_string(), "termtitle".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "termtitle");
    }

    // ============================================================================
    // Backward Compatibility Tests
    // ============================================================================
    //
    // These tests verify that simple templates (without advanced syntax) produce
    // consistent output through the AST system. The key difference from legacy:
    // - Legacy: missing variables stay as "{var}"
    // - AST: missing variables become "" (use fallbacks or conditional segments)
    //
    // For templates without advanced features, the AST system handles them
    // correctly as long as all required variables are provided.

    #[test]
    fn test_backward_compat_basic_placeholder() {
        // Legacy: interpolate("{name}", {"name": "myproject"}) → "myproject"
        let nodes = parse_template("{name}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "myproject".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myproject");
    }

    #[test]
    fn test_backward_compat_multiple_variables() {
        // Legacy: interpolate("{repo}:{branch}", {"repo": "myrepo", "branch": "main"}) → "myrepo:main"
        let nodes = parse_template("{repo}:{branch}");
        let mut vars = HashMap::new();
        vars.insert("repo".to_string(), "myrepo".to_string());
        vars.insert("branch".to_string(), "main".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myrepo:main");
    }

    #[test]
    fn test_backward_compat_static_strings() {
        // Legacy: interpolate("static title", {}) → "static title"
        let nodes = parse_template("static title");
        let vars = HashMap::new();

        assert_eq!(interpolate_ast(&nodes, &vars), "static title");
    }

    #[test]
    fn test_backward_compat_mixed_literal_and_variable() {
        // Legacy: interpolate("Project: {name}", {"name": "termtitle"}) → "Project: termtitle"
        let nodes = parse_template("Project: {name}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "termtitle".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "Project: termtitle");
    }

    #[test]
    fn test_backward_compat_dotted_placeholders() {
        // Legacy: interpolate("{package.name} v{package.version}", vars) → "myapp v1.0.0"
        let nodes = parse_template("{package.name} v{package.version}");
        let mut vars = HashMap::new();
        vars.insert("package.name".to_string(), "myapp".to_string());
        vars.insert("package.version".to_string(), "1.0.0".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "myapp v1.0.0");
    }

    #[test]
    fn test_backward_compat_missing_variable_behavior() {
        // DIFFERENCE: Legacy leaves "{missing}" as-is, AST returns ""
        // This is intentional - use fallbacks or conditional segments for graceful degradation
        let nodes = parse_template("{name} - {missing}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "test".to_string());

        // AST behavior: missing variables without fallback become empty
        assert_eq!(interpolate_ast(&nodes, &vars), "test - ");

        // For legacy-compatible behavior, use fallback syntax:
        let nodes_with_fallback = parse_template("{name} - {missing:default}");
        assert_eq!(interpolate_ast(&nodes_with_fallback, &vars), "test - default");

        // Or use conditional segments to hide the entire segment:
        let nodes_conditional = parse_template("{name}{ - {missing}}");
        assert_eq!(interpolate_ast(&nodes_conditional, &vars), "test");
    }

    #[test]
    fn test_backward_compat_empty_vars_map() {
        // Legacy: interpolate("no placeholders", {}) → "no placeholders"
        let nodes = parse_template("no placeholders");
        let vars = HashMap::new();

        assert_eq!(interpolate_ast(&nodes, &vars), "no placeholders");
    }

    #[test]
    fn test_backward_compat_complex_template() {
        // Legacy: interpolate("{dir} - {package.name}", vars) → "mydir - mypackage"
        let nodes = parse_template("{dir} - {package.name}");
        let mut vars = HashMap::new();
        vars.insert("dir".to_string(), "mydir".to_string());
        vars.insert("package.name".to_string(), "mypackage".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "mydir - mypackage");
    }

    #[test]
    fn test_backward_compat_all_vars_present() {
        // When all variables are present, behavior is identical to legacy
        let nodes = parse_template("{repo} on {branch} v{version}");
        let mut vars = HashMap::new();
        vars.insert("repo".to_string(), "termtitle".to_string());
        vars.insert("branch".to_string(), "main".to_string());
        vars.insert("version".to_string(), "1.0.0".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "termtitle on main v1.0.0");
    }

    #[test]
    fn test_backward_compat_graceful_degradation_with_fallbacks() {
        // New feature that improves on legacy: fallback values
        // Legacy had no mechanism for this - missing vars stayed as placeholders
        let nodes = parse_template("{env:production} - {region:us-east-1}");
        let mut vars = HashMap::new();
        vars.insert("env".to_string(), "staging".to_string());
        // region is missing, should use fallback

        assert_eq!(interpolate_ast(&nodes, &vars), "staging - us-east-1");

        // Both missing - should use both fallbacks
        let vars_empty = HashMap::new();
        assert_eq!(interpolate_ast(&nodes, &vars_empty), "production - us-east-1");
    }

    // ============================================================================
    // Tests for extract_required_variables and extract_all_variables
    // ============================================================================

    #[test]
    fn test_extract_required_simple() {
        let nodes = parse_template("{name}");
        let required = extract_required_variables(&nodes);
        assert_eq!(required, vec!["name".to_string()]);
    }

    #[test]
    fn test_extract_required_multiple() {
        let nodes = parse_template("{name} v{version}");
        let required = extract_required_variables(&nodes);
        assert_eq!(required, vec!["name".to_string(), "version".to_string()]);
    }

    #[test]
    fn test_extract_required_with_conditional() {
        let nodes = parse_template("{name}{ • v{version}}");
        let required = extract_required_variables(&nodes);
        // Only {name} is required, {version} is inside conditional segment
        assert_eq!(required, vec!["name".to_string()]);
    }

    #[test]
    fn test_extract_required_all_optional() {
        let nodes = parse_template("{ {name}}{ v{version}}");
        let required = extract_required_variables(&nodes);
        // All variables are inside conditional segments - none required
        assert!(required.is_empty());
    }

    #[test]
    fn test_extract_required_complex() {
        let nodes = parse_template("{pkg.name}{ [{git.branch}]}{ • v{pkg.version}}");
        let required = extract_required_variables(&nodes);
        // Only {pkg.name} is outside conditional segments
        assert_eq!(required, vec!["pkg.name".to_string()]);
    }

    #[test]
    fn test_extract_required_with_fallback() {
        let nodes = parse_template("{name}{env:production}");
        let required = extract_required_variables(&nodes);
        // Both are at top level, so both are "required" (though env has fallback)
        assert_eq!(required, vec!["name".to_string(), "env".to_string()]);
    }

    #[test]
    fn test_extract_all_simple() {
        let nodes = parse_template("{name}");
        let all = extract_all_variables(&nodes);
        assert_eq!(all, vec!["name".to_string()]);
    }

    #[test]
    fn test_extract_all_with_conditional() {
        let nodes = parse_template("{name}{ • v{version}}");
        let all = extract_all_variables(&nodes);
        assert!(all.contains(&"name".to_string()));
        assert!(all.contains(&"version".to_string()));
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn test_extract_all_nested_conditionals() {
        let nodes = parse_template("{name}{ • {version}{ ({env})}}");
        let all = extract_all_variables(&nodes);
        assert!(all.contains(&"name".to_string()));
        assert!(all.contains(&"version".to_string()));
        assert!(all.contains(&"env".to_string()));
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn test_extract_all_complex() {
        let nodes = parse_template("{pkg.name}{ [{git.branch}]}{ • v{pkg.version}{ by {pkg.author}}}");
        let all = extract_all_variables(&nodes);
        assert!(all.contains(&"pkg.name".to_string()));
        assert!(all.contains(&"git.branch".to_string()));
        assert!(all.contains(&"pkg.version".to_string()));
        assert!(all.contains(&"pkg.author".to_string()));
        assert_eq!(all.len(), 4);
    }

    #[test]
    fn test_extract_no_duplicates() {
        let nodes = parse_template("{name} - {name}");
        let all = extract_all_variables(&nodes);
        assert_eq!(all, vec!["name".to_string()]);
    }

    // ============================================================================
    // Tests for extract_path_variables
    // ============================================================================

    #[test]
    fn test_extract_path_variables_simple() {
        let nodes = parse_template("{package.name}");
        let paths = extract_path_variables(&nodes);
        assert_eq!(paths, vec!["package.name".to_string()]);
    }

    #[test]
    fn test_extract_path_variables_multiple() {
        let nodes = parse_template("{package.name} v{package.version}");
        let paths = extract_path_variables(&nodes);
        assert!(paths.contains(&"package.name".to_string()));
        assert!(paths.contains(&"package.version".to_string()));
        assert_eq!(paths.len(), 2);
    }

    #[test]
    fn test_extract_path_variables_with_modifiers() {
        let nodes = parse_template("{package.name|truncate:20} v{package.version}");
        let paths = extract_path_variables(&nodes);
        assert!(paths.contains(&"package.name".to_string()));
        assert!(paths.contains(&"package.version".to_string()));
        assert_eq!(paths.len(), 2);
    }

    #[test]
    fn test_extract_path_variables_with_fallbacks() {
        let nodes = parse_template("{package.name:unknown}{ v{package.version:0.0.0}}");
        let paths = extract_path_variables(&nodes);
        assert!(paths.contains(&"package.name".to_string()));
        assert!(paths.contains(&"package.version".to_string()));
        assert_eq!(paths.len(), 2);
    }

    #[test]
    fn test_extract_path_variables_with_icon_map() {
        let nodes = parse_template("{git.status|icon:clean=✓,dirty=✗}");
        let paths = extract_path_variables(&nodes);
        assert_eq!(paths, vec!["git.status".to_string()]);
    }

    #[test]
    fn test_extract_path_variables_chained_modifiers() {
        let nodes = parse_template("{package.name|lower|truncate:10}");
        let paths = extract_path_variables(&nodes);
        assert_eq!(paths, vec!["package.name".to_string()]);
    }

    #[test]
    fn test_extract_path_variables_nested_conditionals() {
        let nodes = parse_template("{pkg.name}{ v{pkg.version}{ by {pkg.author|truncate:20}}}");
        let paths = extract_path_variables(&nodes);
        assert!(paths.contains(&"pkg.name".to_string()));
        assert!(paths.contains(&"pkg.version".to_string()));
        assert!(paths.contains(&"pkg.author".to_string()));
        assert_eq!(paths.len(), 3);
    }

    #[test]
    fn test_extract_path_variables_mixed_with_simple() {
        // Should only return variables with dots
        let nodes = parse_template("{name} - {package.name|upper}");
        let paths = extract_path_variables(&nodes);
        assert_eq!(paths, vec!["package.name".to_string()]);
    }

    #[test]
    fn test_extract_path_variables_no_paths() {
        // Template with no path variables should return empty
        let nodes = parse_template("{name} {version}");
        let paths = extract_path_variables(&nodes);
        assert!(paths.is_empty());
    }

    #[test]
    fn test_extract_path_variables_deeply_nested() {
        let nodes = parse_template("{data.nested.deep.value}");
        let paths = extract_path_variables(&nodes);
        assert_eq!(paths, vec!["data.nested.deep.value".to_string()]);
    }

    // ============================================================================
    // Path Modifier Tests
    // ============================================================================

    #[test]
    fn test_modifier_basename() {
        let nodes = parse_template("{path|basename}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user/project".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "project");
    }

    #[test]
    fn test_modifier_basename_file() {
        let nodes = parse_template("{path|basename}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user/project/main.rs".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "main.rs");
    }

    #[test]
    fn test_modifier_dirname() {
        let nodes = parse_template("{path|dirname}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user/project".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "/home/user");
    }

    #[test]
    fn test_modifier_dirname_file() {
        let nodes = parse_template("{path|dirname}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user/project/main.rs".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "/home/user/project");
    }

    #[test]
    fn test_modifier_extension() {
        let nodes = parse_template("{path|ext}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "main.rs".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "rs");
    }

    #[test]
    fn test_modifier_extension_full_name() {
        let nodes = parse_template("{path|extension}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user/project/main.rs".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "rs");
    }

    #[test]
    fn test_modifier_extension_none() {
        let nodes = parse_template("{path|ext}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "Makefile".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "");
    }

    #[test]
    fn test_modifier_stem() {
        let nodes = parse_template("{path|stem}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "main.rs".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "main");
    }

    #[test]
    fn test_modifier_stem_full_path() {
        let nodes = parse_template("{path|stem}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user/project/main.rs".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "main");
    }

    #[test]
    fn test_modifier_stem_no_extension() {
        let nodes = parse_template("{path|stem}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "Makefile".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "Makefile");
    }

    #[test]
    fn test_modifier_parent_default() {
        // parent without arg defaults to depth 1
        let nodes = parse_template("{path|parent}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user/project/src".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "project");
    }

    #[test]
    fn test_modifier_parent_depth_1() {
        let nodes = parse_template("{path|parent:1}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user/project/src".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "project");
    }

    #[test]
    fn test_modifier_parent_depth_2() {
        let nodes = parse_template("{path|parent:2}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user/project/src".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "user");
    }

    #[test]
    fn test_modifier_parent_depth_too_deep() {
        let nodes = parse_template("{path|parent:10}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "");
    }

    #[test]
    fn test_path_modifiers_chained() {
        // Get parent directory's name in uppercase
        let nodes = parse_template("{path|parent|upper}");
        let mut vars = HashMap::new();
        vars.insert("path".to_string(), "/home/user/project/src".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "PROJECT");
    }

    #[test]
    fn test_path_modifiers_in_template() {
        // Real-world use case: show directory basename in title
        let nodes = parse_template("{dir|basename}{ [{branch}]}");
        let mut vars = HashMap::new();
        vars.insert("dir".to_string(), "/home/user/my-project".to_string());
        vars.insert("branch".to_string(), "main".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "my-project [main]");
    }

    // ============================================================================
    // Conditional Segment with Empty Result Tests
    // ============================================================================

    #[test]
    fn test_conditional_segment_empty_icon_result() {
        // When icon modifier maps to empty string, the whole segment should collapse
        let nodes = parse_template("{repo} [{branch}]{ {status|icon:clean=,dirty=󰣪}}");
        let mut vars = HashMap::new();
        vars.insert("repo".to_string(), "chezmoi".to_string());
        vars.insert("branch".to_string(), "master".to_string());
        vars.insert("status".to_string(), "clean".to_string());

        // The segment "{ {status|icon:...}}" should collapse entirely when icon is empty
        assert_eq!(interpolate_ast(&nodes, &vars), "chezmoi [master]");
    }

    #[test]
    fn test_conditional_segment_nonempty_icon_result() {
        // When icon modifier maps to a non-empty string, segment should be visible
        let nodes = parse_template("{repo} [{branch}]{ {status|icon:clean=,dirty=󰣪}}");
        let mut vars = HashMap::new();
        vars.insert("repo".to_string(), "chezmoi".to_string());
        vars.insert("branch".to_string(), "master".to_string());
        vars.insert("status".to_string(), "dirty".to_string());

        assert_eq!(interpolate_ast(&nodes, &vars), "chezmoi [master] 󰣪");
    }

    #[test]
    fn test_conditional_segment_whitespace_only_collapses() {
        // Segment with only whitespace after variable expansion should collapse
        let nodes = parse_template("{name}{ {empty}}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "test".to_string());
        vars.insert("empty".to_string(), "".to_string());

        // The segment contains " " + "" which is whitespace-only, should collapse
        assert_eq!(interpolate_ast(&nodes, &vars), "test");
    }

    #[test]
    fn test_conditional_segment_with_content_preserved() {
        // Segment with actual content should preserve surrounding whitespace
        let nodes = parse_template("{name}{ {value}}");
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "test".to_string());
        vars.insert("value".to_string(), "content".to_string());

        // The segment contains " " + "content" which is not whitespace-only
        assert_eq!(interpolate_ast(&nodes, &vars), "test content");
    }

    #[test]
    fn test_wildcard_icon_exact_match() {
        // Exact match should take precedence over wildcard
        let nodes = parse_template("{var|icon:0=empty,*=present}");
        let mut vars = HashMap::new();
        vars.insert("var".to_string(), "0".to_string());

        // Should use exact match "0=empty", not wildcard
        assert_eq!(interpolate_ast(&nodes, &vars), "empty");
    }

    #[test]
    fn test_wildcard_icon_nonzero() {
        // Non-zero value should match wildcard
        let nodes = parse_template("{var|icon:0=empty,*=present}");
        let mut vars = HashMap::new();
        vars.insert("var".to_string(), "5".to_string());

        // Should use wildcard match since "5" is non-zero
        assert_eq!(interpolate_ast(&nodes, &vars), "present");
    }

    #[test]
    fn test_wildcard_icon_zero() {
        // Zero value without exact match should return original
        let nodes = parse_template("{var|icon:*=present}");
        let mut vars = HashMap::new();
        vars.insert("var".to_string(), "0".to_string());

        // Should return "0" since wildcard doesn't match zero
        assert_eq!(interpolate_ast(&nodes, &vars), "0");
    }
}
