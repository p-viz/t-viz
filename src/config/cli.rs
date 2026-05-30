use clap::Parser;
use std::path::PathBuf;

/// Terminal Audio Visualizer — GPU-accelerated demoscene visuals in your terminal.
#[derive(Parser, Debug)]
#[command(name = "t-viz", about = "Terminal Audio Visualizer")]
pub struct Cli {
    /// Path to an audio file, folder of audio files, or .m3u playlist (default: checks `music/` folder)
    #[arg(name = "PATH")]
    pub audio_path: Option<PathBuf>,

    /// FFT bin gain multiplier
    #[arg(long, default_value = "1.0")]
    pub gain: f32,

    /// Render resolution (default: 320x240)
    #[arg(long, default_value = "320x240")]
    pub resolution: String,

    /// Character grid size [developer/advanced option] (auto-detect terminal size if not specified)
    #[arg(long)]
    pub grid: Option<String>,

    /// Transition speed between presets (slow/standard/fast)
    #[arg(long, default_value = "standard")]
    pub transition_speed: String,

    /// Terminal output refresh rate in FPS (10-60, default: 60)
    #[arg(long, default_value = "60")]
    pub refresh_rate: u32,

    /// Path to a preset directory or file (default: presets/). Loads all presets from a directory or a single preset file.
    #[arg(long, default_value = "presets", alias = "shader-dir", alias = "shader")]
    pub preset: String,

    /// Skip registering built-in presets (Equaliser Bars, Spectrogram).
    #[arg(long)]
    pub no_builtins: bool,

    /// Preset auto-advance interval in seconds (0 = disabled, default: 60).
    #[arg(long, default_value = "60")]
    pub preset_interval: u64,

    /// Enable developer mode: hot-reload updates modified files and shows error shaders on failure.
    #[arg(long)]
    pub dev_mode: bool,
}
