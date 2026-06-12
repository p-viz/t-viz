use clap::Parser;
use t_viz::config::Cli;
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

    // Check for deprecated --shader-dir/--shader flags
    let args: Vec<String> = std::env::args().collect();
    let has_deprecated = args.iter().any(|a| {
        let lower = a.to_lowercase();
        lower == "--shader-dir"
            || lower == "--shader"
            || lower.starts_with("--shader-dir=")
            || lower.starts_with("--shader=")
    });
    if has_deprecated {
        tracing::warn!("[warning] --shader-dir/--shader is deprecated, use --preset instead");
    }

    // 4 MB stack: the MilkDrop math engine and GLSL transpiler use deep
    // recursion that overflows the default 2 MB thread stack during
    // shader compilation. Do not remove or reduce without testing with
    // a full MilkDrop preset load.
    let handle = std::thread::Builder::new()
        .name("visualizer-main".to_string())
        .stack_size(4 * 1024 * 1024)
        .spawn(move || match t_viz::engine::VisualizerApp::new(cli) {
            Ok(mut app) => {
                app.run();
            }
            Err(e) => {
                tracing::error!("Initialization failed: {}", e);
                std::process::exit(1);
            }
        })
        .expect("Failed to spawn visualizer thread");

    let _ = handle.join();
}
