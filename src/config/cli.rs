use clap::Parser;

use crate::config::settings::{Toggle, parse_toggle};

/// Parse sensitivity level: very-low (0.1), low (0.5), default (1.0), high (2.0), or numeric value
fn parse_sensitivity(s: &str) -> Result<f32, String> {
    match s {
        "very-low" | "very_low" => Ok(0.1),
        "low" => Ok(0.5),
        "default" => Ok(1.0),
        "high" => Ok(2.0),
        custom => custom.parse::<f32>().map_err(|_| {
            format!(
                "Invalid sensitivity '{}': use very-low, low, default, high, or a numeric value",
                custom
            )
        }),
    }
}

/// Terminal Audio Visualizer — GPU-accelerated demoscene visuals in your terminal.
#[derive(Parser, Debug)]
#[command(name = "t-viz", about = "Terminal Audio Visualizer")]
pub struct Cli {
    /// Path to a config file (TOML format)
    #[arg(long)]
    pub config: Option<String>,

    /// Path to an audio file, folder of audio files, or .m3u playlist
    #[arg(long)]
    pub media: Option<String>,

    /// FFT sensitivity level: very-low (0.1), low (0.5), default (1.0), high (2.0)
    #[arg(long, default_value = "default", value_parser = parse_sensitivity)]
    pub sensitivity: f32,

    /// Transition speed: slow (1000ms), standard (500ms), fast (200ms), random (250-1000ms), or custom ms value (e.g. 750)
    #[arg(long, default_value = "random")]
    pub transition_speed: String,

    /// Terminal output refresh rate in FPS (10-60, default: 60)
    #[arg(long, default_value = "60")]
    pub refresh_rate: u32,

    /// Path to a preset directory or file (default: presets/). Loads all presets from a directory or a single preset file.
    #[arg(
        long,
        default_value = "presets",
        alias = "shader-dir",
        alias = "shader"
    )]
    pub preset: String,

    /// Enable/disable built-in presets (Equaliser Bars, Spectrogram)
    #[arg(long, default_value = "on", value_parser = parse_toggle)]
    pub builtins: Toggle,

    /// Preset auto-advance interval in seconds (0 = disabled, 1 = smoke-test, 5+ production, default: 15).
    #[arg(long, default_value = "15")]
    pub preset_interval: u64,

    /// Enable developer mode: hot-reload updates modified files and shows error shaders on failure.
    #[arg(long, default_value = "off", value_parser = parse_toggle)]
    pub dev_mode: Toggle,

    /// Resolution scale multiplier (1-8, default: 1). Higher values super-sample before TUI downsampling at increased GPU/VRAM cost.
    #[arg(long, default_value = "1")]
    pub scale: u32,

    /// Enable hard cuts: beat-triggered instant preset switches (mutually exclusive with --glitch-cuts).
    #[arg(long, default_value = "on", value_parser = parse_toggle)]
    pub hard_cuts: Toggle,

    /// Enable glitch cuts: beat-triggered glitch effect display followed by instant preset switch (mutually exclusive with --hard-cuts).
    #[arg(long, default_value = "off", value_parser = parse_toggle)]
    pub glitch_cuts: Toggle,

    /// Enable microphone input capture instead of loopback.
    #[arg(long, default_value = "off", value_parser = parse_toggle)]
    pub mic: Toggle,

    /// Path to a Songlengths.md5 / Songlengths.txt file for C64 SID duration lookup.
    #[arg(long)]
    pub songlengths: Option<String>,

    /// Retro demoscene mode: glitch beat-cuts, startup decrunch greets, copper raster bars, mirrored VU meters, and rotating text effects.
    #[arg(long, default_value_t = false)]
    pub retro: bool,
}

/// Production clamp for preset auto-advance: 0 = disabled, 1 = smoke-test
/// exception (keeps rapid cycle for corpus verification), 2-4 clamp to 5s
/// to avoid GPU pipeline-thrash on MilkDrop presets. Values >=5 pass through.
pub fn clamp_preset_interval(secs: u64) -> u64 {
    match secs {
        0 | 1 => secs,
        2..=4 => {
            tracing::warn!(
                "preset_interval {}s below production minimum 5s — clamping to 5s (use 1 for smoke tests, 0 to disable)",
                secs
            );
            5
        }
        _ => secs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clamp_preset_interval() {
        assert_eq!(clamp_preset_interval(0), 0);
        assert_eq!(clamp_preset_interval(1), 1);
        assert_eq!(clamp_preset_interval(2), 5);
        assert_eq!(clamp_preset_interval(4), 5);
        assert_eq!(clamp_preset_interval(5), 5);
        assert_eq!(clamp_preset_interval(15), 15);
        assert_eq!(clamp_preset_interval(120), 120);
    }

    #[test]
    fn test_parse_sensitivity_presets() {
        assert_eq!(parse_sensitivity("very-low"), Ok(0.1));
        assert_eq!(parse_sensitivity("very_low"), Ok(0.1));
        assert_eq!(parse_sensitivity("low"), Ok(0.5));
        assert_eq!(parse_sensitivity("default"), Ok(1.0));
        assert_eq!(parse_sensitivity("high"), Ok(2.0));
    }

    #[test]
    fn test_parse_sensitivity_numeric() {
        assert_eq!(parse_sensitivity("1.5"), Ok(1.5));
        assert_eq!(parse_sensitivity("0.0"), Ok(0.0));
        assert_eq!(parse_sensitivity("-1.0"), Ok(-1.0));
    }

    #[test]
    fn test_parse_sensitivity_invalid() {
        assert!(parse_sensitivity("invalid").is_err());
        assert!(parse_sensitivity("").is_err());
        assert!(parse_sensitivity("default-extra").is_err());
    }
}
