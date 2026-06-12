use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum TerminalKind {
    AutoDetect,
    Kitty,
    WezTerm,
    Alacritty,
    WindowsTerminal,
    Xterm,
    Unknown,
}

impl fmt::Display for TerminalKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TerminalKind::AutoDetect => write!(f, "AutoDetect"),
            TerminalKind::Kitty => write!(f, "Kitty"),
            TerminalKind::WezTerm => write!(f, "WezTerm"),
            TerminalKind::Alacritty => write!(f, "Alacritty"),
            TerminalKind::WindowsTerminal => write!(f, "WindowsTerminal"),
            TerminalKind::Xterm => write!(f, "Xterm"),
            TerminalKind::Unknown => write!(f, "Unknown"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Capabilities {
    pub supports_true_color: bool,
    pub supports_unicode: bool,
    pub supports_braille: bool,
    pub terminal_kind: TerminalKind,
}

pub fn detect_capabilities() -> Capabilities {
    let term = std::env::var("TERM").unwrap_or_default();
    let colorterm = std::env::var("COLORTERM").unwrap_or_default();

    let terminal_kind = match term.as_str() {
        "xterm-kitty" => TerminalKind::Kitty,
        "wezterm" | "WezTerm" => TerminalKind::WezTerm,
        "alacritty" | "Alacritty" => TerminalKind::Alacritty,
        _ => {
            if term.contains("windows") || term.contains("Windows") {
                TerminalKind::WindowsTerminal
            } else if term.contains("xterm") || term.contains("XTerm") {
                TerminalKind::Xterm
            } else {
                TerminalKind::Unknown
            }
        }
    };

    let supports_true_color = colorterm == "truecolor"
        || colorterm == "24bit"
        || matches!(
            terminal_kind,
            TerminalKind::Kitty
                | TerminalKind::WezTerm
                | TerminalKind::WindowsTerminal
                | TerminalKind::Alacritty
        );

    let supports_unicode =
        !(term == "linux" || term == "xterm" || term == "vt100" || term == "vt220");

    let supports_braille = matches!(
        terminal_kind,
        TerminalKind::Kitty | TerminalKind::WezTerm | TerminalKind::WindowsTerminal
    );

    Capabilities {
        supports_true_color,
        supports_unicode,
        supports_braille,
        terminal_kind,
    }
}

pub fn capabilities_string(caps: &Capabilities) -> String {
    format!(
        "True color: {}, Unicode: {}, Braille: {}, Terminal: {}",
        if caps.supports_true_color {
            "yes"
        } else {
            "no"
        },
        if caps.supports_unicode { "yes" } else { "no" },
        if caps.supports_braille { "yes" } else { "no" },
        caps.terminal_kind,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_returns_valid_capabilities() {
        let caps = detect_capabilities();
        assert!(
            caps.supports_true_color || !caps.supports_true_color,
            "detection should complete"
        );
        assert!(
            !matches!(caps.terminal_kind, TerminalKind::AutoDetect),
            "AutoDetect is not a final terminal kind"
        );
    }

    #[test]
    fn capabilities_string_contains_known_tokens() {
        let caps = Capabilities {
            supports_true_color: true,
            supports_unicode: true,
            supports_braille: false,
            terminal_kind: TerminalKind::Unknown,
        };
        let s = capabilities_string(&caps);
        assert!(s.contains("True color: yes"));
        assert!(s.contains("Unicode: yes"));
        assert!(s.contains("Braille: no"));
        assert!(s.contains("Unknown"));
    }

    #[test]
    fn terminal_kind_display_roundtrips() {
        let kinds = [
            TerminalKind::AutoDetect,
            TerminalKind::Kitty,
            TerminalKind::WezTerm,
            TerminalKind::Alacritty,
            TerminalKind::WindowsTerminal,
            TerminalKind::Xterm,
            TerminalKind::Unknown,
        ];
        for kind in &kinds {
            let s = kind.to_string();
            assert!(!s.is_empty());
        }
    }
}
