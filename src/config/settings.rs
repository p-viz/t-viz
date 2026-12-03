use serde::Deserialize;
use std::path::{Path, PathBuf};

/// On/off toggle for CLI options (case-insensitive)
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Toggle {
    On,
    Off,
}

impl Toggle {
    pub fn is_on(&self) -> bool {
        matches!(self, Toggle::On)
    }
}

impl std::fmt::Display for Toggle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Toggle::On => write!(f, "on"),
            Toggle::Off => write!(f, "off"),
        }
    }
}

impl std::str::FromStr for Toggle {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_toggle(s)
    }
}

/// Persistent settings loaded from TOML config file
#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub media: Option<String>,
    pub sensitivity: Option<String>,
    pub transition_speed: Option<String>,
    pub refresh_rate: Option<u32>,
    pub preset: Option<String>,
    pub builtins: Option<Toggle>,
    pub preset_interval: Option<u64>,
    pub dev_mode: Option<Toggle>,
    pub scale: Option<u32>,
    pub hard_cuts: Option<Toggle>,
    pub glitch_cuts: Option<Toggle>,
    pub mic: Option<Toggle>,
    pub songlengths: Option<String>,
    pub retro: Option<bool>,
}

impl Settings {
    /// Load settings from a TOML file
    pub fn from_file(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let settings: Settings = match toml::from_str(&content) {
            Ok(s) => s,
            Err(e) => {
                // Fallback: normalize Windows backslash paths to forward slashes.
                // TOML treats \m, \u, \s etc. as invalid escape sequences,
                // causing parse failures on Windows paths like "D:\music".
                let normalized = content.replace('\\', "/");
                match toml::from_str::<Settings>(&normalized) {
                    Ok(s) => {
                        tracing::warn!(
                            "Config file at {} contained backslash path separators. \
                             Use single-quoted strings or forward slashes for paths, \
                             e.g. `media = 'C:/music'` instead of `media = \"C:\\music\"`",
                            path.display()
                        );
                        s.normalize_paths()
                    }
                    Err(_) => {
                        tracing::error!("Failed to parse config file at {}: {}", path.display(), e);
                        return Err(e.into());
                    }
                }
            }
        };
        Ok(settings)
    }

    /// Normalize backslash path separators to forward slashes in path fields
    fn normalize_paths(self) -> Self {
        Settings {
            media: self.media.map(|s| s.replace('\\', "/")),
            preset: self.preset.map(|s| s.replace('\\', "/")),
            songlengths: self.songlengths.map(|s| s.replace('\\', "/")),
            ..self
        }
    }

    /// Find config file: next to binary as "config.toml", or custom path
    pub fn find_config(custom_path: Option<&str>) -> Option<PathBuf> {
        if let Some(path) = custom_path {
            let p = PathBuf::from(path);
            if p.exists() {
                return Some(p);
            }
            tracing::warn!("Config file not found: {}", path);
            return None;
        }

        // Look for config.toml next to the binary
        if let Ok(exe_path) = std::env::current_exe()
            && let Some(exe_dir) = exe_path.parent()
        {
            let config_path = exe_dir.join("config.toml");
            if config_path.exists() {
                return Some(config_path);
            }
        }

        None
    }
}

/// Parse toggle value: "on"/"off" (case-insensitive)
pub fn parse_toggle(s: &str) -> Result<Toggle, String> {
    match s.to_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Ok(Toggle::On),
        "off" | "false" | "no" | "0" => Ok(Toggle::Off),
        _ => Err(format!(
            "Invalid toggle '{}': use on/off, true/false, yes/no, or 1/0",
            s
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_toggle_valid_on() {
        let ok_cases = ["on", "ON", "true", "True", "yes", "YES", "1"];
        for s in ok_cases {
            assert_eq!(parse_toggle(s), Ok(Toggle::On));
        }
    }

    #[test]
    fn test_parse_toggle_valid_off() {
        let ok_cases = ["off", "OFF", "false", "False", "no", "NO", "0"];
        for s in ok_cases {
            assert_eq!(parse_toggle(s), Ok(Toggle::Off));
        }
    }

    #[test]
    fn test_parse_toggle_invalid() {
        let err_cases = ["on_not", "yesyes", "2", "maybe", ""];
        for s in err_cases {
            assert!(parse_toggle(s).is_err());
        }
    }

    #[test]
    fn test_toggle_display_and_helpers() {
        assert!(Toggle::On.is_on());
        assert!(!Toggle::Off.is_on());
        assert_eq!(format!("{}", Toggle::On), "on");
        assert_eq!(format!("{}", Toggle::Off), "off");
        assert_eq!("on".parse::<Toggle>(), Ok(Toggle::On));
        assert_eq!("off".parse::<Toggle>(), Ok(Toggle::Off));
    }

    #[test]
    fn test_settings_deserialize_songlengths() {
        let toml_str = r#"
            media = "music/retro"
            songlengths = "docs/Songlengths.md5"
        "#;
        let s: Settings = toml::from_str(toml_str).expect("parse settings");
        assert_eq!(s.media.as_deref(), Some("music/retro"));
        assert_eq!(s.songlengths.as_deref(), Some("docs/Songlengths.md5"));
    }
}
