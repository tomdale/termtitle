//! OSC (Operating System Command) escape sequences for setting terminal titles.

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};

/// Target for setting terminal title
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleTarget {
    /// Window title only (OSC 2)
    Window,
    /// Tab/icon name only (OSC 1)
    Tab,
    /// Both window and tab (OSC 0)
    Both,
    /// iTerm2 session name (proprietary)
    Session,
}

impl TitleTarget {
    /// Parse from string representation
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "window" => Some(TitleTarget::Window),
            "tab" => Some(TitleTarget::Tab),
            "both" => Some(TitleTarget::Both),
            "session" => Some(TitleTarget::Session),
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
        TitleTarget::Session => {
            // iTerm2 proprietary escape sequence for session name
            // Uses SetUserVar with base64-encoded value
            let encoded = BASE64.encode(title.as_bytes());
            format!("\x1b]1337;SetUserVar=termtitle={}\x07", encoded)
        }
    }
}

/// Generate escape sequences for multiple targets
pub fn set_titles(targets: &[TitleTarget], title: &str) -> String {
    targets
        .iter()
        .map(|t| set_title(*t, title))
        .collect::<Vec<_>>()
        .join("")
}

/// Reset title to empty (let terminal use default)
pub fn reset_title(target: TitleTarget) -> String {
    set_title(target, "")
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn test_session_title() {
        let result = set_title(TitleTarget::Session, "test");
        // "test" base64 encoded is "dGVzdA=="
        assert_eq!(result, "\x1b]1337;SetUserVar=termtitle=dGVzdA==\x07");
    }

    #[test]
    fn test_multiple_targets() {
        let result = set_titles(&[TitleTarget::Window, TitleTarget::Tab], "test");
        assert_eq!(result, "\x1b]2;test\x07\x1b]1;test\x07");
    }
}
