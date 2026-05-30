use clap::Parser;
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tracing_subscriber::EnvFilter;

use t_viz::controls::input::{KeyEvent, KeyboardInput};
use t_viz::audio::AudioFormat;
use t_viz::engine::state::{AppState, EngineState, PresetRepeatMode};
use t_viz::engine::Engine;
use t_viz::fft::bands;
use t_viz::fft::eq_bins::{EqBinCenters, FFT_SIZE, NUM_EQ_BINS};
use t_viz::fft::features::{AudioFeatures, BeatDetector};
use t_viz::fft::processor::FFTProcessor;
use t_viz::renderer::{GpuRenderer, RenderConfig, TransitionSpeed};
use t_viz::transport::render_info_bar;
use t_viz::transport::Transport;
use t_viz::transport::convert;
use t_viz::transport::output;
use t_viz::vis::{EffectRegistry, PresetSource};
use t_viz::shaders::loader::discover_shaders_with_check;
use t_viz::shaders::HotReloadHandler;
use t_viz::shaders::hot_reload::watch_shader_directory;
use t_viz::shaders::ShaderFormat;
use t_viz::shaders::{clear_error_log, write_error_entry};

const DEFAULT_MUSIC_FOLDER: &str = "music";

/// Terminal Audio Visualizer — GPU-accelerated demoscene visuals in your terminal.
#[derive(Parser, Debug)]
#[command(name = "t-viz", about = "Terminal Audio Visualizer")]
struct Cli {
    /// Path to an audio file, folder of audio files, or .m3u playlist (default: checks `music/` folder)
    #[arg(name = "PATH")]
    audio_path: Option<PathBuf>,

    /// FFT bin gain multiplier
    #[arg(long, default_value = "1.0")]
    gain: f32,

    /// Render resolution (default: 320x240)
    #[arg(long, default_value = "320x240")]
    resolution: String,

    /// Character grid size [developer/advanced option] (auto-detect terminal size if not specified)
    #[arg(long)]
    grid: Option<String>,

    /// Transition speed between presets (slow/standard/fast)
    #[arg(long, default_value = "standard")]
    transition_speed: String,

    /// Terminal output refresh rate in FPS (10-60, default: 60)
    #[arg(long, default_value = "60")]
    refresh_rate: u32,

    /// Path to a preset directory or file (default: presets/). Loads all presets from a directory or a single preset file.
    #[arg(long, default_value = "presets", alias = "shader-dir", alias = "shader")]
    preset: String,

    /// Skip registering built-in presets (Equaliser Bars, Spectrogram).
    #[arg(long)]
    no_builtins: bool,

    /// Preset auto-advance interval in seconds (0 = disabled, default: 60).
    #[arg(long, default_value = "60")]
    preset_interval: u64,

    /// Enable developer mode: hot-reload updates modified files and shows error shaders on failure.
    #[arg(long)]
    dev_mode: bool,
}

/// Scan a directory for supported audio files.
/// Returns files sorted alphabetically, case-insensitive.
fn scan_audio_files(dir: &std::path::Path, recursive: bool) -> Vec<String> {
    use std::ffi::OsStr;
    const SUPPORTED: &[&str] = &["mp3", "flac", "wav", "ogg"];
    let mut files = Vec::new();

    let entries: Vec<_> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).collect(),
        Err(e) => {
            eprintln!("Error reading directory {}: {}", dir.display(), e);
            return files;
        }
    };

    for entry in &entries {
        let path = entry.path();
        if path.is_dir() && recursive {
            let sub_files = scan_audio_files(&path, true);
            files.extend(sub_files);
        } else if path.is_file() {
            let ext = path.extension()
                .and_then(OsStr::to_str)
                .map(|s| s.to_lowercase())
                .unwrap_or_default();
            if SUPPORTED.contains(&ext.as_str()) {
                files.push(path.to_string_lossy().to_string());
            }
        }
    }

    files.sort_by_key(|a| a.to_lowercase());
    files
}

/// Check for a default `music/` folder and attempt to load audio from it.
/// Returns `true` if a playlist was successfully loaded, `false` otherwise.
fn load_default_music(state: &mut EngineState, engine: &mut Engine) -> bool {
    let music_path = std::path::PathBuf::from(DEFAULT_MUSIC_FOLDER);
    if !music_path.is_dir() {
        return false;
    }
    let files = scan_audio_files(&music_path, true);
    if files.is_empty() {
        tracing::info!("Default music folder '{}' found but contains no supported audio files", DEFAULT_MUSIC_FOLDER);
        return false;
    }
    state.set_playlist(files);
    let first = state.playlist[0].clone();
    state.current_file = Some(first.clone());
    match engine.load(&first) {
        Ok(format) => {
            state.track_duration = duration_from_format(&format);
            state.track_format = Some(format);
            state.track_meta = engine.get_track_meta();
            state.transition(AppState::Playing);
            if let Err(e) = engine.play() {
                tracing::error!("Failed to start playback: {}", e);
            }
            tracing::info!("Loaded {} file(s) from default music folder", state.playlist.len());
            true
        }
        Err(e) => {
            tracing::error!("Failed to load first track from default music folder: {}", e);
            false
        }
    }
}

/// Parse a .m3u playlist file, returning a list of absolute file paths.
///
/// - One path per line
/// - Lines starting with `#` are skipped (comments, EXTINF, etc.)
/// - Blank lines are skipped
/// - Relative paths are resolved against the .m3u file's parent directory
/// - URL entries (http://, https://) are skipped with a warning
fn parse_m3u(path: &std::path::Path) -> Vec<String> {
    use std::ffi::OsStr;
    use std::path::Path;

    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error reading playlist {}: {}", path.display(), e);
            return Vec::new();
        }
    };

    let parent = path.parent().unwrap_or(Path::new("."));
    const SUPPORTED: &[&str] = &["mp3", "flac", "wav", "ogg"];
    let mut files = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            tracing::warn!("Skipping URL entry in playlist: {}", trimmed);
            continue;
        }

        let resolved = if Path::new(trimmed).is_absolute() {
            Path::new(trimmed).to_path_buf()
        } else {
            parent.join(trimmed)
        };

        let ext = resolved.extension()
            .and_then(OsStr::to_str)
            .map(|s| s.to_lowercase())
            .unwrap_or_default();
        if !SUPPORTED.contains(&ext.as_str()) {
            tracing::warn!("Skipping unsupported file type in playlist: {} (ext: {})", resolved.display(), ext);
            continue;
        }

        if resolved.exists() {
            files.push(resolved.to_string_lossy().to_string());
        } else {
            tracing::warn!("File not found in playlist: {}", resolved.display());
        }
    }

    files
}

fn duration_from_format(format: &AudioFormat) -> Option<Duration> {
    if format.sample_rate > 0 {
        Some(Duration::from_secs_f64(
            format.total_samples as f64 / format.sample_rate as f64,
        ))
    } else {
        None
    }
}

/// RAII guard for terminal state (raw mode + alternate screen).
/// Restores the terminal on Drop — runs on normal exit, early return, and panic unwinding.
struct TerminalGuard;

impl TerminalGuard {
    fn new() -> Result<Self, String> {
        KeyboardInput::setup()?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        KeyboardInput::cleanup();
    }
}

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
        lower == "--shader-dir" || lower == "--shader"
            || lower.starts_with("--shader-dir=") || lower.starts_with("--shader=")
    });
    if has_deprecated {
        tracing::warn!("[warning] --shader-dir/--shader is deprecated, use --preset instead");
    }

    // Setup terminal with RAII guard — cleanup always runs on Drop
    let mut keyboard = KeyboardInput::new();
    let _guard = match TerminalGuard::new() {
        Ok(g) => g,
        Err(e) => {
            tracing::error!("Failed to setup terminal: {}", e);
            return;
        }
    };

    // Initialize engine
    let mut engine = Engine::new();
    let mut state = EngineState::new();

    // Preset auto-advance interval (PRES-01)
    let preset_interval = Duration::from_secs(cli.preset_interval);
    state.preset_interval = preset_interval;

    // Load from combined positional argument (file/folder/playlist), default music folder, or run in demo mode
    if let Some(ref path) = cli.audio_path {
        if !path.exists() {
            tracing::error!("Error: Specified path does not exist: {}", path.display());
            return;
        }

        if path.is_dir() {
            let files = scan_audio_files(path, true);
            if files.is_empty() {
                tracing::error!("No supported audio files found in folder: {}", path.display());
                return;
            }
            state.set_playlist(files);
            let first = state.playlist[0].clone();
            state.current_file = Some(first.clone());
            match engine.load(&first) {
                Ok(format) => {
                    state.track_duration = duration_from_format(&format);
                    state.track_format = Some(format);
                    state.track_meta = engine.get_track_meta();
                    state.transition(AppState::Playing);
                    if let Err(e) = engine.play() {
                        tracing::error!("Failed to start playback: {}", e);
                    }
                }
                Err(e) => {
                    tracing::error!("Failed to load first track: {}", e);
                    return;
                }
            }
        } else {
            // It's a file
            let ext = path.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();

            if ext == "m3u" || ext == "m3u8" {
                let files = parse_m3u(path);
                if files.is_empty() {
                    tracing::error!("No valid audio files found in playlist: {}", path.display());
                    return;
                }
                state.set_playlist(files);
                let first = state.playlist[0].clone();
                state.current_file = Some(first.clone());
                match engine.load(&first) {
                    Ok(format) => {
                        state.track_duration = duration_from_format(&format);
                        state.track_format = Some(format);
                        state.track_meta = engine.get_track_meta();
                        state.transition(AppState::Playing);
                        if let Err(e) = engine.play() {
                            tracing::error!("Failed to start playback: {}", e);
                        }
                    }
                    Err(e) => {
                        tracing::error!("Failed to load first playlist track: {}", e);
                        return;
                    }
                }
            } else {
                // Treat as single audio file
                let file_path = path.to_string_lossy().to_string();
                state.current_file = Some(file_path.clone());
                match engine.load(&file_path) {
                    Ok(format) => {
                        state.track_duration = duration_from_format(&format);
                        state.track_format = Some(format);
                        state.track_meta = engine.get_track_meta();
                        state.transition(AppState::Playing);
                        if let Err(e) = engine.play() {
                            tracing::error!("Failed to resume playback: {}", e);
                        }
                    }
                    Err(e) => {
                        tracing::error!("Failed to load audio: {}", e);
                        return;
                    }
                }
            }
        }
    } else if !load_default_music(&mut state, &mut engine) {
        // Music folder check failed (folder missing or empty) — demo mode
        state.transition(AppState::Playing);
        tracing::info!("No audio file specified — running in demo mode with time-based visualization");
    }

    // Initialize FFT processing components
    let mut fft_processor = FFTProcessor::new(FFT_SIZE);
    let band_config = bands::default_band_config(FFT_SIZE);
    let mut beat_detector = BeatDetector::new(0.3, 120);

    // EQ bin centers (pre-computed, 512 logarithmically-spaced frequencies 20Hz-16kHz)
    let eq_centers = EqBinCenters::new();
    // Per-frame state for smoothed EQ bins and global rolling max normalization
    let mut prev_eq_bins = [0.0f32; NUM_EQ_BINS];
    let mut eq_rolling_max: f32 = 0.0;

    // Parse resolution argument
    let res_parts: Vec<&str> = cli.resolution.split('x').collect();
    let (width, height) = if res_parts.len() == 2 {
        (res_parts[0].parse::<u32>().unwrap_or(1920),
         res_parts[1].parse::<u32>().unwrap_or(1080))
    } else {
        (1920, 1080)
    };

    // Auto-detect terminal size at startup
    let (term_cols, term_rows) = crossterm::terminal::size().unwrap_or((120, 40));
    let (term_w, term_h) = (term_cols as u32, term_rows as u32);

    // Parse grid argument: use CLI override if provided, otherwise auto-detect
    let (grid_w, grid_h) = match &cli.grid {
        Some(g) => {
            let parts: Vec<&str> = g.split('x').collect();
            if parts.len() == 2 {
                (parts[0].parse::<u32>().unwrap_or(term_w),
                 parts[1].parse::<u32>().unwrap_or(term_h))
            } else {
                (term_w, term_h)
            }
        }
        None => (term_w, term_h),
    };
    let is_grid_overridden = cli.grid.is_some();
    let grid_override_w = grid_w;
    let grid_override_h = grid_h;

    // Parse transition speed
    let transition_speed = match cli.transition_speed.as_str() {
        "slow" => TransitionSpeed::Slow,
        "fast" => TransitionSpeed::Fast,
        _ => TransitionSpeed::Standard,
    };

    // Clamp refresh rate
    let refresh_rate = cli.refresh_rate.clamp(10, 60);
    if cli.refresh_rate != refresh_rate {
        tracing::warn!(
            "refresh_rate {} out of range (10-60), clamped to {}",
            cli.refresh_rate,
            refresh_rate
        );
    }

    let render_config = RenderConfig {
        width,
        height,
        grid_width: grid_w,
        grid_height: grid_h,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed,
        grid_refresh_rate: refresh_rate,
    };

    // Initialize GPU renderer (headless wgpu)
    let mut gpu_renderer = match pollster::block_on(
        GpuRenderer::new(&render_config)
    ) {
        Ok(renderer) => renderer,
        Err(e) => {
            tracing::error!("Failed to initialize GPU renderer: {:?}", e);
            return;
        }
    };

    // Initialize terminal transport
    let mut transport = Transport::new(&render_config);
    tracing::info!(
        "Terminal: {}",
        t_viz::transport::capabilities_string(transport.capabilities())
    );

    // Create EffectRegistry and register built-in presets
    let mut registry = EffectRegistry::new();

    if !cli.no_builtins {
        registry.register_builtin("Equaliser Bars", PresetSource::BuiltInEqualiser);
        registry.register_builtin("Spectrogram", PresetSource::BuiltInSpectrogram);
    }

    gpu_renderer.set_effect_registry(registry);

    // Load external presets from the preset path (metadata only)
    let mut skipped_presets: Vec<(String, String)> = Vec::new();
    let preset_path = PathBuf::from(&cli.preset);
    if preset_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&preset_path) {
            let format = t_viz::shaders::loader::detect_format(&preset_path, &content);
            let is_isf = t_viz::shaders::isf::extract_isf_block(&content).is_some();
            let diag = match format {
                ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
                    t_viz::shaders::check_compatibility(&content, is_isf).err()
                }
                _ => None,
            };
            let format = if diag.is_some() {
                ShaderFormat::Incompatible
            } else {
                format
            };
            
            let mut name = preset_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("unknown")
                .to_string();
            if preset_path.extension().and_then(|e| e.to_str()) == Some("json") {
                name = format!("{} (JSON)", name);
            }
            
            if format == ShaderFormat::Incompatible {
                if let Some(d) = diag {
                    tracing::warn!("Skipping {}: {}", preset_path.display(), d.human_readable());
                    skipped_presets.push((name, d.human_readable()));
                } else {
                    tracing::warn!("Skipping {}: incompatible shader", preset_path.display());
                    skipped_presets.push((name, "incompatible shader".to_string()));
                }
            } else if let Some(r) = gpu_renderer.effects.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                r.register_external(name, preset_path.clone(), format, diag);
            }
        } else {
            tracing::warn!("Failed to read preset file {}", preset_path.display());
        }
    } else if preset_path.is_dir() {
        let discovered = discover_shaders_with_check(&preset_path);
        if discovered.is_empty() {
            tracing::info!("No preset files found in {}", cli.preset);
        }
        for (path, format, diagnostic) in &discovered {
            let mut name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("unknown").to_string();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                name = format!("{} (JSON)", name);
            }
            if *format == ShaderFormat::Incompatible {
                if let Some(diag) = diagnostic {
                    tracing::warn!("Skipping {}: {}", path.display(), diag.human_readable());
                    skipped_presets.push((name, diag.human_readable()));
                } else {
                    tracing::warn!("Skipping {}: incompatible shader", path.display());
                    skipped_presets.push((name, "incompatible shader".to_string()));
                }
                continue;
            }
            if let Some(r) = gpu_renderer.effects.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                r.register_external(name, path.clone(), format.clone(), diagnostic.clone());
            }
        }
    } else {
        tracing::info!("Preset path '{}' not found, skipping external preset loading", cli.preset);
    }

    // Write error log entries for skipped presets
    if let Err(e) = clear_error_log() {
        tracing::warn!("Failed to clear error log: {}", e);
    }
    state.skipped_presets_count = skipped_presets.len() as u32;
        state.skipped_message_frames_remaining = 60;
    for (name, reason) in &skipped_presets {
        if let Err(e) = write_error_entry(name, reason) {
            tracing::warn!("Failed to write shader error entry for '{}': {}", name, e);
        }
    }
    let skipped_count = skipped_presets.len() as u32;
    if skipped_count > 0 {
        tracing::info!("{} preset(s) skipped due to incompatibility", skipped_count);
    }

  // Shared state for hot-reload error reporting (visible to main loop)
    let shared_state = Arc::new(Mutex::new(EngineState::new()));
    gpu_renderer.set_engine_state(Arc::clone(&shared_state));

    // Start hot-reload watcher for preset directory or file
    let _watcher = if preset_path.is_dir() || preset_path.is_file() {
        let (watch_dir, watch_file) = if preset_path.is_file() {
            (preset_path.parent().unwrap_or(std::path::Path::new(".")).to_path_buf(), Some(preset_path.clone()))
        } else {
            (preset_path.clone(), None)
        };

        let handler = HotReloadHandler::new(
            Arc::clone(&gpu_renderer.device),
            RenderConfig {
                width: gpu_renderer.config.width,
                height: gpu_renderer.config.height,
                grid_width: gpu_renderer.config.grid_width,
                grid_height: gpu_renderer.config.grid_height,
                texture_format: gpu_renderer.config.texture_format,
                transition_speed: gpu_renderer.config.transition_speed.clone(),
                grid_refresh_rate: gpu_renderer.config.grid_refresh_rate,
            },
            gpu_renderer.get_effects_clone(),
            Arc::clone(&shared_state),
            |name, reason| {
                let _ = write_error_entry(name, reason);
            },
            watch_file,
        );

        match watch_shader_directory(&watch_dir, handler) {
            Ok((w, _handler)) => Some(w),
            Err(e) => {
                tracing::warn!("Failed to start preset watcher: {}", e);
                None
            }
        }
    } else {
        None
    };

    // Update EngineState::total_presets to match actual effect count
    state.total_presets = gpu_renderer.effect_count();

    // Preset auto-advance logging (PRES-01)
    if preset_interval.as_secs() > 0 {
        tracing::info!("Preset auto-advance interval: {}s", preset_interval.as_secs());
    } else {
        tracing::info!("Preset auto-advance disabled (--preset-interval 0)");
    }

    // Main loop — orchestrates audio engine, FFT analysis, keyboard input,
    // GPU rendering, and terminal display
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let trigger_prefetch_for_current = |gpu_renderer: &GpuRenderer, state: &EngineState| {
            if state.total_presets <= 1 {
                return;
            }
            let next_index = if state.preset_shuffle && !state.preset_shuffle_order.is_empty() {
                let order = &state.preset_shuffle_order;
                let current_pos = order.iter().position(|&idx| idx == state.current_preset).unwrap_or(0);
                order[(current_pos + 1) % order.len()]
            } else {
                (state.current_preset + 1) % state.total_presets
            };

            let prev_index = if state.preset_shuffle && !state.preset_shuffle_order.is_empty() {
                let order = &state.preset_shuffle_order;
                let current_pos = order.iter().position(|&idx| idx == state.current_preset).unwrap_or(0);
                order[(current_pos as i32 - 1 + order.len() as i32) as usize % order.len()]
            } else {
                if state.current_preset > 0 {
                    state.current_preset - 1
                } else {
                    state.total_presets.saturating_sub(1)
                }
            };

            let effects_clone = gpu_renderer.get_effects_clone();
            let device_clone = Arc::clone(&gpu_renderer.device);
            let config_clone = gpu_renderer.config.clone();

            EffectRegistry::trigger_prefetch(
                Arc::clone(&effects_clone),
                next_index,
                Arc::clone(&device_clone),
                config_clone.clone(),
                Some(Arc::clone(&shared_state)),
            );
            EffectRegistry::trigger_prefetch(
                effects_clone,
                prev_index,
                device_clone,
                config_clone,
                Some(Arc::clone(&shared_state)),
            );
        };

        // Initial prefetch for the starting preset
        trigger_prefetch_for_current(&gpu_renderer, &state);
        let mut last_frame = Instant::now();

        // Rolling max normalization state for EQ bins is now in eq_rolling_max

        let mut last_term_cols = render_config.grid_width;
        let mut last_term_rows = render_config.grid_height;

        'running: loop {
            // Calculate frame delta for time tracking
            let now = Instant::now();
            let delta = now.duration_since(last_frame);
            last_frame = now;
            if state.app_state == AppState::Playing {
                state.advance_time(delta);
            }

            // Decrement skipped message display timer
            if state.skipped_message_frames_remaining > 0 {
                state.skipped_message_frames_remaining = state.skipped_message_frames_remaining.saturating_sub(1);
            }

            // Decrement hot-reload error display timer (from shared state)
            // Only display error in info bar when dev_mode is enabled.
            // In non-dev mode, still consume the error state to prevent stale data accumulation.
            let hot_reload_error = if cli.dev_mode {
                if let Ok(mut s) = shared_state.lock() {
                    if s.hot_reload_error_frames_remaining > 0 {
                        s.hot_reload_error_frames_remaining = s.hot_reload_error_frames_remaining.saturating_sub(1);
                        s.last_hot_reload_error.clone()
                    } else {
                        s.last_hot_reload_error.take()
                    }
                } else {
                    None
                }
            } else {
                // Non-dev mode: still consume error state to prevent frame count accumulation,
                // but don't display it. This keeps the error timer progressing correctly.
                if let Ok(mut s) = shared_state.lock() {
                    if s.hot_reload_error_frames_remaining > 0 {
                        s.hot_reload_error_frames_remaining = s.hot_reload_error_frames_remaining.saturating_sub(1);
                        if s.hot_reload_error_frames_remaining == 0 {
                            s.last_hot_reload_error.take();
                        }
                        None
                    } else {
                        s.last_hot_reload_error.take();
                        None
                    }
                } else {
                    None
                }
            };

            // Check if the effect registry has changed (add/remove) and sync state
            if let Ok(mut s) = shared_state.lock() {
                if s.effects_dirty {
                    s.effects_dirty = false;
                    // Sync total preset count and clear crossfade to prevent stale index crashes
                    state.total_presets = gpu_renderer.effect_count();
                    if state.current_preset >= state.total_presets {
                        state.current_preset = 0;
                    }
                    gpu_renderer.activate_effect(state.current_preset);

                    // If shuffle is active, regenerate the shuffle order
                    if state.preset_shuffle {
                        state.preset_shuffle_order = (0..state.total_presets).collect();
                        use rand::seq::SliceRandom;
                        state.preset_shuffle_order.shuffle(&mut rand::thread_rng());
                    }

                    // Clear any in-progress crossfade that may reference stale effect indices
                    let _ = gpu_renderer.clear_crossfade();
                    trigger_prefetch_for_current(&gpu_renderer, &state);
                }
            }

            // Poll keyboard input
            let key_event = keyboard.poll();

            // Check for resize events (handled outside key event guard so
            // terminal-only resize events without simultaneous key presses work)
            if let Some((cols, rows)) = keyboard.last_resize.take() {
                let new_cols = cols as u32;
                let new_rows = rows as u32;
                if new_cols != last_term_cols || new_rows != last_term_rows {
                    last_term_cols = new_cols;
                    last_term_rows = new_rows;
                    let resize_w = if is_grid_overridden { grid_override_w } else { new_cols };
                    let resize_h = if is_grid_overridden { grid_override_h } else { new_rows };
                    tracing::info!("Terminal resized: {}x{} (resized to: {}x{})", cols, rows, resize_w, resize_h);
                    transport.resize(resize_w, resize_h);
                    if let Err(e) = gpu_renderer.resize(resize_w, resize_h) {
                        tracing::error!("GPU resize failed: {:?}", e);
                    }
                }
            }

            if let Some(key_event) = key_event {
                match key_event {
                    KeyEvent::PlayPause => {
                        if state.app_state == AppState::Playing {
                            engine.pause();
                            state.transition(AppState::Paused);
                        } else if state.app_state == AppState::Paused {
                            if let Err(e) = engine.play() {
                                tracing::error!("Failed to resume playback: {}", e);
                            }
                            state.transition(AppState::Playing);
                        } else if state.app_state == AppState::Loading {
                            state.transition(AppState::Playing);
                        }
                    }
                    KeyEvent::Stop => {
                        engine.stop();
                        state.transition(AppState::Loading);
                    }
                    KeyEvent::Quit => {
                        state.transition(AppState::Quitting);
                        break 'running;
                    }
                    KeyEvent::SeekForward => {
                        let seek_delta = Duration::from_secs(5);
                        let new_pos = state.elapsed.saturating_add(seek_delta);
                        if let Err(e) = engine.seek(new_pos) {
                            tracing::error!("Seek forward failed: {}", e);
                        } else {
                            state.elapsed = new_pos;
                            tracing::info!("Seek forward {}s → position: {:?}", seek_delta.as_secs(), new_pos);
                        }
                    }
                    KeyEvent::SeekBackward => {
                        let seek_delta = Duration::from_secs(5);
                        let new_pos = state.elapsed.saturating_sub(seek_delta);
                        if let Err(e) = engine.seek(new_pos) {
                            tracing::error!("Seek backward failed: {}", e);
                        } else {
                            state.elapsed = new_pos;
                            tracing::info!("Seek backward {}s → position: {:?}", seek_delta.as_secs(), new_pos);
                        }
                    }
                    KeyEvent::NextTrack => {
                        if state.has_playlist() {
                            if let Some(next_path) = state.next_track() {
                                tracing::info!("Next track: {}", next_path);
                                engine.stop();
                                state.current_file = Some(next_path.clone());
                                match engine.load(&next_path) {
                                    Ok(format) => {
                                        state.track_duration = duration_from_format(&format);
                                        state.track_format = Some(format);
                                        state.track_meta = engine.get_track_meta();
                                        state.info_scroll = 0;
                                        state.transition(AppState::Playing);
                                        if let Err(e) = engine.play() {
                                            tracing::error!("Failed to play next track: {}", e);
                                        }
                                    }
                                    Err(e) => {
                                        tracing::error!("Failed to load next track: {}", e);
                                        state.transition(AppState::Playing);
                                    }
                                }
                            }
                        }
                    }
                    KeyEvent::PreviousTrack => {
                        if state.has_playlist() {
                            if let Some(track_path) = state.previous_track() {
                                tracing::info!("Previous track: {}", track_path);
                                engine.stop();
                                state.current_file = Some(track_path.clone());
                                match engine.load(&track_path) {
                                    Ok(format) => {
                                        state.track_duration = duration_from_format(&format);
                                        state.track_format = Some(format);
                                        state.track_meta = engine.get_track_meta();
                                        state.info_scroll = 0;
                                        state.transition(AppState::Playing);
                                        if let Err(e) = engine.play() {
                                            tracing::error!("Failed to play previous track: {}", e);
                                        }
                                    }
                                    Err(e) => {
                                        tracing::error!("Failed to load previous track: {}", e);
                                        state.transition(AppState::Playing);
                                    }
                                }
                            }
                        }
                    }
                    KeyEvent::ToggleInfo => {
                        state.cycle_info_mode();
                    }
                    KeyEvent::ToggleShuffle => {
                        state.toggle_shuffle();
                        tracing::info!("Shuffle toggled: {}", state.shuffle);
                    }
                    KeyEvent::ToggleRepeat => {
                        state.cycle_repeat();
                        tracing::info!("Repeat mode: {:?}", state.repeat_mode);
                    }
                    KeyEvent::PresetShuffle => {
                        state.toggle_preset_shuffle();
                    }
                    KeyEvent::PresetLock => {
                        state.cycle_preset_repeat();
                        tracing::info!("Preset repeat mode: {:?}", state.preset_repeat_mode);
                    }
                    KeyEvent::PresetPrev => {
                        let old_index = gpu_renderer.active_effect_index();
                        state.cycle_preset_prev_with_shuffle();
                        gpu_renderer.activate_effect(state.current_preset);
                        let transition_ms = render_config.transition_speed.transition_duration_ms();
                        gpu_renderer.handle_preset_switch(old_index, state.current_preset, transition_ms / 1000.0);
                        trigger_prefetch_for_current(&gpu_renderer, &state);
                    }
                    KeyEvent::PresetNext => {
                        let old_index = gpu_renderer.active_effect_index();
                        state.cycle_preset_with_shuffle();
                        gpu_renderer.activate_effect(state.current_preset);
                        let transition_ms = render_config.transition_speed.transition_duration_ms();
                        gpu_renderer.handle_preset_switch(old_index, state.current_preset, transition_ms / 1000.0);
                        trigger_prefetch_for_current(&gpu_renderer, &state);
                    }
                }
            }

            // Auto-advance presets (PRES-01)
            if state.app_state == AppState::Playing
                && preset_interval.as_secs() > 0
                && state.preset_repeat_mode != PresetRepeatMode::Off
                && state.last_preset_advance.elapsed() >= preset_interval
            {
                let old_index = gpu_renderer.active_effect_index();
                state.cycle_preset_with_shuffle();
                gpu_renderer.activate_effect(state.current_preset);
                let transition_ms = render_config.transition_speed.transition_duration_ms();
                gpu_renderer.handle_preset_switch(old_index, state.current_preset, transition_ms / 1000.0);
                tracing::info!(
                    "Auto-advanced to preset {} ({})",
                    state.current_preset,
                    gpu_renderer.active_effect_name()
                );
                trigger_prefetch_for_current(&gpu_renderer, &state);
            }

            // Auto-advance: if decode thread signaled EOF, move to next track
            if state.has_playlist() && engine.track_ended() {
                tracing::info!("Track ended — advancing to next track");
                if let Some(next_path) = state.next_track() {
                    engine.stop();
                    state.current_file = Some(next_path.clone());
                    match engine.load(&next_path) {
                        Ok(format) => {
                            state.track_duration = duration_from_format(&format);
                            state.track_format = Some(format);
                            state.track_meta = engine.get_track_meta();
                            state.info_scroll = 0;
                            state.transition(AppState::Playing);
                            if let Err(e) = engine.play() {
                                tracing::error!("Failed to play next track: {}", e);
                            }
                        }
                        Err(e) => {
                            tracing::error!("Failed to load next track: {}", e);
                            state.transition(AppState::Playing);
                        }
                    }
                } else {
                    tracing::info!("No more tracks in playlist — continuing with demo visualization");
                }
            }

            // Process FFT if playing or paused
            if state.is_visualizing() {
                // Read samples from the dedicated FFT snapshot buffer (updated by
                // the decode thread each cycle — never shares a buffer with cpal)
                let fft_buf = engine.player_fft_buffer();
                let mut samples = vec![0.0f32; FFT_SIZE];

                {
                    let buf = fft_buf.lock().unwrap_or_else(|e| e.into_inner());
                    let to_copy = buf.len().min(samples.len());
                    let start_idx = buf.len().saturating_sub(to_copy);
                    samples[..to_copy].copy_from_slice(&buf[start_idx..start_idx + to_copy]);
                }

                // Run FFT on the samples
                let spectrum = fft_processor.process(&samples);
                let bands_energy = bands::compute_band_energy(&spectrum, &band_config, fft_processor.band_history_mut());

                // Map raw FFT spectrum to 512 EQ-style bins using Gaussian-weighted
                // averaging around logarithmically-spaced center frequencies (20Hz-16kHz).
                // Includes EMA smoothing (factor 0.35) and rolling max normalization.
                let sample_rate = engine.sample_rate() as f32;
                let bins = eq_centers.process(
                    &spectrum,
                    sample_rate,
                    &mut prev_eq_bins,
                    0.35,       // EMA smooth factor (per plan recommendation)
                    &mut eq_rolling_max,
                    0.9995,     // Rolling max decay per frame
                    cli.gain,
                );

                let waveform: [f32; 512] = {
                    let buf = &fft_buf.lock().unwrap_or_else(|e| e.into_inner());
                    let mut wave = [0.0f32; 512];
                    let to_copy = buf.len().min(512);
                    let start_idx = buf.len().saturating_sub(to_copy);
                    wave[..to_copy].copy_from_slice(&buf[start_idx..start_idx + to_copy]);
                    wave
                };

                let fft_samples = &fft_buf.lock().unwrap_or_else(|e| e.into_inner());
                let sample_len = fft_samples.len();
                let (rms_l, rms_r) = if sample_len >= 2 {
                    let mut sum_l: f32 = 0.0;
                    let mut sum_r: f32 = 0.0;
                    let count = sample_len / 2;
                    for i in 0..count {
                        sum_l += fft_samples[i * 2] * fft_samples[i * 2];
                        sum_r += fft_samples[i * 2 + 1] * fft_samples[i * 2 + 1];
                    }
                    ((sum_l / count as f32).sqrt(), (sum_r / count as f32).sqrt())
                } else {
                    let sum: f32 = fft_samples.iter().map(|s| s * s).sum();
                    let rms = if sample_len > 0 { (sum / sample_len as f32).sqrt() } else { 0.0 };
                    (rms, rms)
                };

                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default();
                let secs = now.as_secs();
                let nanos = now.subsec_nanos() as f32 / 1_000_000_000.0;
                let i_date = [
                    (secs / 31536000) as f32,
                    ((secs as f32 % 31536000.0) / 2592000.0 + 1.0).floor().min(12.0),
                    (secs / 86400) as f32,
                    (secs % 3600) as f32 + nanos,
                ];

                let mut features = AudioFeatures::from_band_energy(&bands_energy)
                    .with_bins(bins)
                    .with_waveform(waveform)
                    .with_i_audio_level(rms_l, rms_r)
                    .with_i_date(i_date);
                let is_beat = beat_detector.detect(&features);
                features = features.with_beat(is_beat);

                // GPU visualization rendering (always runs at 60fps)
                let elapsed_secs = state.elapsed.as_secs_f32();
                let dt_secs = delta.as_secs_f32();
                if let Err(e) = gpu_renderer.render_frame(&features, elapsed_secs, dt_secs) {
                    tracing::error!("GPU render error: {:?}", e);
                }
                // Render loop does not sync state.current_preset to active_effect_index.
                // This preserves user's intended preset selection if compilation fails and
                // the renderer falls back to Equaliser Bars.

                // GPU readback + terminal output (throttled to refresh_rate FPS)
                if transport.should_render() {
                    let mut readback_encoder = gpu_renderer.device.create_command_encoder(
                        &wgpu::CommandEncoderDescriptor {
                            label: Some("Readback Encoder"),
                        },
                    );

                    gpu_renderer.begin_readback(&mut readback_encoder);
                    gpu_renderer.queue.submit(std::iter::once(readback_encoder.finish()));

                    match gpu_renderer.readback_pixels() {
                        Ok(pixels) => {
                            convert::pixels_to_grid(
                                &pixels,
                                render_config.width,
                                render_config.height,
                                &mut transport.grid,
                                &transport.capabilities,
                                &transport.glyph_renderer,
                            );
                            let filename = state.current_file.as_deref().unwrap_or("Demo Mode");
                            let play_state = match state.app_state {
                                AppState::Playing => ">",
                                AppState::Paused => "||",
                                _ => ">>",
                            };
                            // Build preset section for info bar (right-aligned)
                            let preset_cycling = match state.preset_repeat_mode {
                                PresetRepeatMode::Off => " R".to_string(),
                                PresetRepeatMode::Sequential => String::new(),
                                PresetRepeatMode::Shuffle => String::new(),
                            };
                            let preset_shuffle_str = if state.preset_shuffle { " S" } else { "" };
                            let active_preset_name = gpu_renderer.active_effect_name();
                            let preset_section = if preset_cycling.is_empty()
                                && preset_shuffle_str.is_empty()
                                && active_preset_name.is_empty()
                            {
                                String::new()
                            } else {
                                format!(
                                    "{}{} {}",
                                    active_preset_name, preset_shuffle_str, preset_cycling
                                )
                            };
                            render_info_bar(
                                &mut transport.grid,
                                filename,
                                play_state,
                                state.elapsed,
                                state.track_duration,
                                state.info_mode,
                                state.track_format.as_ref(),
                                state.track_meta.as_ref(),
                                state.shuffle,
                                state.repeat_mode,
                                state.preset_repeat_mode,
                                state.preset_shuffle,
                                &active_preset_name,
                                state.info_scroll,
                                &preset_section,
                                state.skipped_presets_count,
                                state.skipped_message_frames_remaining,
                                hot_reload_error.as_deref(),
                            );
                            let _ = output::write_grid(
                                &transport.grid,
                                Some(&transport.previous_grid),
                                &mut transport.stdout,
                            );
                            std::mem::swap(&mut transport.grid, &mut transport.previous_grid);
                        }
                        Err(e) => {
                            tracing::error!("GPU readback error: {:?}", e);
                        }
                    }
                }

                // Log beat detection
                if is_beat {
                    tracing::info!("Beat detected!");
                }
            }

            // Frame rate limiting (target 60fps = 16666 microseconds per frame)
            let target_frame_time = std::time::Duration::from_micros(16666);
            let elapsed = now.elapsed();
            if elapsed < target_frame_time {
                std::thread::sleep(target_frame_time - elapsed);
            }
        }
    }));

    // Handle panic
    if let Err(err) = result {
        eprintln!("Application panicked: {:?}", err);
    }

}
