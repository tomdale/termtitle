//! OSC (Operating System Command) escape sequences for setting terminal titles.

/// Target for setting terminal title
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TitleTarget {
    /// Window title only (OSC 2)
    Window,
    /// Tab/icon name only (OSC 1)
    Tab,
    /// Both window and tab (OSC 0)
    Both,
}

impl TitleTarget {
    /// Parse from string representation
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "window" => Some(TitleTarget::Window),
            "tab" => Some(TitleTarget::Tab),
            "both" => Some(TitleTarget::Both),
            _ => None,
        }
    }
}

/// Generate the OSC escape sequence for setting a title
pub fn set_title(target: TitleTarget, title: &str) -> String {
    match target {
        TitleTarget::Window => format!("\x1b]2;{}\x07", title),
        TitleTarget::Tab => format!("\x1b]1;{}\x07", title),
        TitleTarget::Both => format!("\x1b]0;{}\x07", title),
    }
}

/// Reset title to empty (let terminal use default)
pub fn reset_title(target: TitleTarget) -> String {
    set_title(target, "")
}

/// Check if a specific target is already satisfied
pub fn is_target_satisfied(target: TitleTarget, satisfied: &std::collections::HashSet<TitleTarget>) -> bool {
    match target {
        TitleTarget::Both => {
            // "both" is satisfied if either "both" is already set,
            // OR both window and tab are individually set
            satisfied.contains(&TitleTarget::Both)
                || (satisfied.contains(&TitleTarget::Window)
                    && satisfied.contains(&TitleTarget::Tab))
        }
        TitleTarget::Window => {
            satisfied.contains(&TitleTarget::Window)
                || satisfied.contains(&TitleTarget::Both)
        }
        TitleTarget::Tab => {
            satisfied.contains(&TitleTarget::Tab)
                || satisfied.contains(&TitleTarget::Both)
        }
    }
}

/// Check if all possible targets have been satisfied
pub fn all_targets_satisfied(satisfied: &std::collections::HashSet<TitleTarget>) -> bool {
    // All targets are satisfied when we have window and tab covered
    satisfied.contains(&TitleTarget::Both)
        || (satisfied.contains(&TitleTarget::Window)
            && satisfied.contains(&TitleTarget::Tab))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Generate escape sequences for multiple targets (test helper)
    fn set_titles(targets: &[TitleTarget], title: &str) -> String {
        targets
            .iter()
            .map(|t| set_title(*t, title))
            .collect::<Vec<_>>()
            .join("")
    }

    #[test]
    fn test_window_title() {
        let result = set_title(TitleTarget::Window, "test");
        assert_eq!(result, "\x1b]2;test\x07");
    }

    #[test]
    fn test_tab_title() {
        let result = set_title(TitleTarget::Tab, "test");
        assert_eq!(result, "\x1b]1;test\x07");
    }

    #[test]
    fn test_both_title() {
        let result = set_title(TitleTarget::Both, "test");
        assert_eq!(result, "\x1b]0;test\x07");
    }

    #[test]
    fn test_multiple_targets() {
        let result = set_titles(&[TitleTarget::Window, TitleTarget::Tab], "test");
        assert_eq!(result, "\x1b]2;test\x07\x1b]1;test\x07");
    }
}
