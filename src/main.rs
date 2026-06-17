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
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();

    // Load config file if specified or found next to binary
    let config = Settings::find_config(cli.config.as_deref())
        .and_then(|path| {
            tracing::info!("Loading config from: {}", path.display());
            Settings::from_file(&path).ok()
        })
        .unwrap_or_default();

    // Merge config with CLI args (CLI takes precedence)
    let merged_cli = merge_config(cli, config);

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
