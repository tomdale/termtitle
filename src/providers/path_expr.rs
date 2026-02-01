//! Path expression extraction for structured data.
//!
//! Supports simple dot-notation paths like "name", "package.name", "items.0".

use std::collections::HashMap;

use serde_json::Value as JsonValue;
use toml::Value as TomlValue;

/// Extract a value from JSON using a dot-notation path.
///
/// # Examples
/// - `"name"` extracts the top-level "name" field
/// - `"package.name"` extracts nested fields
/// - `"items.0"` extracts array element at index 0
pub fn extract_json(value: &JsonValue, path: &str) -> Option<String> {
    let segments: Vec<&str> = path.split('.').collect();
    let mut current = value;

    for segment in segments {
        current = if let Ok(index) = segment.parse::<usize>() {
            // Try array access first, then fall back to object key
            current.get(index).or_else(|| current.get(segment))?
        } else {
            current.get(segment)?
        };
    }

    json_value_to_string(current)
}

/// Extract a value from TOML using a dot-notation path.
pub fn extract_toml(value: &TomlValue, path: &str) -> Option<String> {
    let segments: Vec<&str> = path.split('.').collect();
    let mut current = value;

    for segment in segments {
        current = if let Ok(index) = segment.parse::<usize>() {
            // Try array access first, then fall back to table key
            current.get(index).or_else(|| current.get(segment))?
        } else {
            current.get(segment)?
        };
    }

    toml_value_to_string(current)
}

/// Extract multiple values from JSON using dot-notation paths.
/// Returns a map of path -> value for all paths that were successfully extracted.
pub fn extract_json_multi(value: &JsonValue, paths: &[&str]) -> HashMap<String, String> {
    paths
        .iter()
        .filter_map(|path| extract_json(value, path).map(|v| (path.to_string(), v)))
        .collect()
}

/// Extract multiple values from TOML using dot-notation paths.
/// Returns a map of path -> value for all paths that were successfully extracted.
pub fn extract_toml_multi(value: &TomlValue, paths: &[&str]) -> HashMap<String, String> {
    paths
        .iter()
        .filter_map(|path| extract_toml(value, path).map(|v| (path.to_string(), v)))
        .collect()
}

fn json_value_to_string(v: &JsonValue) -> Option<String> {
    match v {
        JsonValue::String(s) => Some(s.clone()),
        JsonValue::Number(n) => Some(n.to_string()),
        JsonValue::Bool(b) => Some(b.to_string()),
        _ => None, // Arrays and objects don't convert to string
    }
}

fn toml_value_to_string(v: &TomlValue) -> Option<String> {
    match v {
        TomlValue::String(s) => Some(s.clone()),
        TomlValue::Integer(n) => Some(n.to_string()),
        TomlValue::Float(f) => Some(f.to_string()),
        TomlValue::Boolean(b) => Some(b.to_string()),
        _ => None, // Arrays, tables, datetimes don't convert to string
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_json_simple() {
        let json: JsonValue = serde_json::json!({"name": "test"});
        assert_eq!(extract_json(&json, "name"), Some("test".to_string()));
    }

    #[test]
    fn test_json_nested() {
        let json: JsonValue = serde_json::json!({"a": {"b": {"c": "deep"}}});
        assert_eq!(extract_json(&json, "a.b.c"), Some("deep".to_string()));
    }

    #[test]
    fn test_json_array() {
        let json: JsonValue = serde_json::json!({"items": ["x", "y", "z"]});
        assert_eq!(extract_json(&json, "items.1"), Some("y".to_string()));
    }

    #[test]
    fn test_json_number() {
        let json: JsonValue = serde_json::json!({"version": 42});
        assert_eq!(extract_json(&json, "version"), Some("42".to_string()));
    }

    #[test]
    fn test_json_bool() {
        let json: JsonValue = serde_json::json!({"enabled": true});
        assert_eq!(extract_json(&json, "enabled"), Some("true".to_string()));
    }

    #[test]
    fn test_json_missing_path() {
        let json: JsonValue = serde_json::json!({"name": "test"});
        assert_eq!(extract_json(&json, "missing"), None);
    }

    #[test]
    fn test_json_object_value() {
        let json: JsonValue = serde_json::json!({"nested": {"a": 1}});
        // Objects don't convert to string
        assert_eq!(extract_json(&json, "nested"), None);
    }

    #[test]
    fn test_toml_simple() {
        let toml: TomlValue = "key = \"value\"".parse().unwrap();
        assert_eq!(extract_toml(&toml, "key"), Some("value".to_string()));
    }

    #[test]
    fn test_toml_nested() {
        let toml: TomlValue = "[section]\nkey = \"value\"".parse().unwrap();
        assert_eq!(
            extract_toml(&toml, "section.key"),
            Some("value".to_string())
        );
    }

    #[test]
    fn test_toml_package_name() {
        let toml: TomlValue = "[package]\nname = \"my-crate\"".parse().unwrap();
        assert_eq!(
            extract_toml(&toml, "package.name"),
            Some("my-crate".to_string())
        );
    }

    #[test]
    fn test_toml_integer() {
        let toml: TomlValue = "version = 1".parse().unwrap();
        assert_eq!(extract_toml(&toml, "version"), Some("1".to_string()));
    }

    #[test]
    fn test_json_multi_all_success() {
        let json: JsonValue = serde_json::json!({
            "package": {"name": "test", "version": "1.0.0"}
        });
        let result = extract_json_multi(&json, &["package.name", "package.version"]);
        assert_eq!(result.len(), 2);
        assert_eq!(result.get("package.name"), Some(&"test".to_string()));
        assert_eq!(result.get("package.version"), Some(&"1.0.0".to_string()));
    }

    #[test]
    fn test_json_multi_partial_success() {
        let json: JsonValue = serde_json::json!({"name": "test"});
        let result = extract_json_multi(&json, &["name", "missing"]);
        assert_eq!(result.len(), 1);
        assert_eq!(result.get("name"), Some(&"test".to_string()));
        assert!(!result.contains_key("missing"));
    }

    #[test]
    fn test_json_multi_all_fail() {
        let json: JsonValue = serde_json::json!({"name": "test"});
        let result = extract_json_multi(&json, &["missing1", "missing2"]);
        assert!(result.is_empty());
    }

    #[test]
    fn test_toml_multi_all_success() {
        let toml: TomlValue = "[package]\nname = \"test\"\nversion = \"1.0.0\""
            .parse()
            .unwrap();
        let result = extract_toml_multi(&toml, &["package.name", "package.version"]);
        assert_eq!(result.len(), 2);
        assert_eq!(result.get("package.name"), Some(&"test".to_string()));
        assert_eq!(result.get("package.version"), Some(&"1.0.0".to_string()));
    }

    #[test]
    fn test_toml_multi_partial_success() {
        let toml: TomlValue = "name = \"test\"".parse().unwrap();
        let result = extract_toml_multi(&toml, &["name", "missing"]);
        assert_eq!(result.len(), 1);
        assert_eq!(result.get("name"), Some(&"test".to_string()));
    }
}
