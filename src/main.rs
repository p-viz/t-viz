use clap::Parser;
use t_viz::config::Cli;
use t_viz::config::settings::Settings;
use tracing_subscriber::EnvFilter;

/// Application entry point that initializes logging, parses CLI options, configures terminal/keyboard, prepares audio/FFT/GPU subsystems, loads presets (including external shader compatibility checks and optional hot-reload), and runs the main event loop for audio playback and terminal visualization.
///
/// The function performs program setup (logging, CLI, terminal guard, engine and renderer initialization), loads audio or falls back to demo mode, prepares FFT and EQ state, registers built-in and external presets (recording skipped/incompatible presets), optionally starts a hot-reload watcher, and then enters a panic-wrapped main loop that handles input, playback control, FFT processing, GPU rendering, terminal output, preset auto-advance, and track auto-advance. On panic the payload is printed to stderr.
///
/// # Examples
///
/// ```no_run
/// // Start the application (examples are marked no_run to avoid running the full app in tests)
/// main();
/// ```
fn main() {
    let cli = Cli::parse();

    // Initialize logging early so config loading diagnostics are visible
    init_logging(cli.dev_mode.is_on());

    // Load config file if specified or found next to binary
    let config = Settings::find_config(cli.config.as_deref())
        .and_then(|path| {
            tracing::info!("Loading config from: {}", path.display());
            Settings::from_file(&path).ok()
        })
        .unwrap_or_default();

    // Merge config with CLI args (CLI takes precedence)
    let merged_cli = merge_config(cli, config);

    // Force the MilkDrop transpiler path for visual A/B testing.
    use t_viz::shaders::loader::{MilkdropTranspilerMode, set_milkdrop_transpiler};
    set_milkdrop_transpiler(match merged_cli.milkdrop_transpiler.as_str() {
        "contract" => MilkdropTranspilerMode::Contract,
        "rewriter" => MilkdropTranspilerMode::Rewriter,
        _ => MilkdropTranspilerMode::Auto,
    });

    // Re-init logging if dev_mode was changed by config file (may be silently
    // ignored if a subscriber is already registered, which is acceptable)
    init_logging(merged_cli.dev_mode.is_on());

    // 4 MB stack: the MilkDrop math engine and GLSL transpiler use deep
    // recursion that overflows the default 2 MB thread stack during
    // shader compilation. Do not remove or reduce without testing with
    // a full MilkDrop preset load.
    let handle = std::thread::Builder::new()
        .name("visualizer-main".to_string())
        .stack_size(4 * 1024 * 1024)
        .spawn(
            move || match t_viz::engine::VisualizerApp::new(merged_cli) {
                Ok(mut app) => {
                    app.run();
                }
                Err(e) => {
                    tracing::error!("Initialization failed: {}", e);
                    std::process::exit(1);
                }
            },
        )
        .expect("Failed to spawn visualizer thread");

    let _ = handle.join();
}

/// Initialize logging dynamically.
/// - If dev_mode is true, writes logs to `t-viz.log` next to the binary (capped at 10 MB).
/// - Otherwise, writes logs to a silent `std::io::sink` to avoid polluting the terminal window.
fn init_logging(dev_mode: bool) {
    if dev_mode {
        let log_file = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.join("t-viz.log")));

        if let Some(log_path) = log_file {
            // Truncate if log exceeds 10 MB to prevent silent disk fill
            if log_path.exists()
                && let Ok(meta) = std::fs::metadata(&log_path)
                && meta.len() > 10_241_024
            {
                let _ = std::fs::OpenOptions::new()
                    .write(true)
                    .truncate(true)
                    .open(&log_path);
            }

            if let Ok(file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_path)
            {
                let _ = tracing_subscriber::fmt()
                    .with_writer(file)
                    .with_env_filter(EnvFilter::from_default_env())
                    .try_init();
                return;
            }
        }
    }

    // Default: discard all logs
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .with_env_filter(EnvFilter::from_default_env())
        .try_init();
}

/// Merge config file settings with CLI args (CLI takes precedence)
fn merge_config(cli: Cli, config: Settings) -> Cli {
    Cli {
        config: cli.config,
        media: cli.media.or(config.media),
        sensitivity: if cli.sensitivity == 1.0 {
            // Check if config has a different value
            config
                .sensitivity
                .as_deref()
                .and_then(parse_sensitivity_value)
                .unwrap_or(cli.sensitivity)
        } else {
            cli.sensitivity
        },
        transition_speed: if cli.transition_speed == "random" {
            config.transition_speed.unwrap_or(cli.transition_speed)
        } else {
            cli.transition_speed
        },
        refresh_rate: if cli.refresh_rate == 60 {
            config.refresh_rate.unwrap_or(cli.refresh_rate)
        } else {
            cli.refresh_rate
        },
        preset: if cli.preset == "presets" {
            config.preset.unwrap_or(cli.preset)
        } else {
            cli.preset
        },
        builtins: if cli.builtins.is_on() {
            config.builtins.unwrap_or(cli.builtins)
        } else {
            cli.builtins
        },
        preset_interval: if cli.preset_interval == 15 {
            config.preset_interval.unwrap_or(cli.preset_interval)
        } else {
            cli.preset_interval
        },
        dev_mode: if !cli.dev_mode.is_on() {
            config.dev_mode.unwrap_or(cli.dev_mode)
        } else {
            cli.dev_mode
        },
        scale: if cli.scale == 4 {
            config.scale.unwrap_or(cli.scale)
        } else {
            cli.scale
        },
        hard_cuts: if cli.hard_cuts.is_on() {
            config.hard_cuts.unwrap_or(cli.hard_cuts)
        } else {
            cli.hard_cuts
        },
        glitch_cuts: if !cli.glitch_cuts.is_on() {
            config.glitch_cuts.unwrap_or(cli.glitch_cuts)
        } else {
            cli.glitch_cuts
        },
        mic: if !cli.mic.is_on() {
            config.mic.unwrap_or(cli.mic)
        } else {
            cli.mic
        },
        milkdrop_transpiler: if cli.milkdrop_transpiler == "auto" {
            config
                .milkdrop_transpiler
                .unwrap_or(cli.milkdrop_transpiler)
        } else {
            cli.milkdrop_transpiler
        },
    }
}

fn parse_sensitivity_value(s: &str) -> Option<f32> {
    match s {
        "very-low" | "very_low" => Some(0.1),
        "low" => Some(0.5),
        "default" => Some(1.0),
        "high" => Some(2.0),
        custom => custom.parse::<f32>().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_init_logging_does_not_panic() {
        // Calling init_logging(false) should run fine and not panic
        init_logging(false);
        // Calling init_logging(true) should run fine and not panic (even if log file cannot be created or already exists)
        init_logging(true);
    }
}
