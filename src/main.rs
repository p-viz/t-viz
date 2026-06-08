use clap::Parser;
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tracing_subscriber::EnvFilter;

use t_viz::audio::{duration_from_format, parse_m3u, scan_audio_files};
use t_viz::config::Cli;
use t_viz::controls::input::{KeyEvent, KeyboardInput};
use t_viz::controls::TerminalGuard;
use t_viz::engine::state::{AppState, EngineState, PresetRepeatMode};
use t_viz::engine::Engine;
use t_viz::fft::bands;
use t_viz::fft::eq_bins::{EqBinCenters, LinearBinCenters, FFT_SIZE, NUM_EQ_BINS};
use t_viz::fft::features::{AudioFeatures, BeatDetector};
use t_viz::fft::processor::FFTProcessor;
use t_viz::renderer::{GpuError, GpuRenderer, RenderConfig, TransitionSpeed};
use t_viz::shaders::{clear_error_log, write_error_entry};
use t_viz::shaders::loader::discover_shaders_with_check;
use t_viz::shaders::HotReloadHandler;
use t_viz::shaders::hot_reload::watch_shader_directory;
use t_viz::shaders::ShaderFormat;
use t_viz::transport::convert;
use t_viz::transport::output;
use t_viz::transport::render_info_bar;
use t_viz::transport::Transport;
use t_viz::vis::{EffectRegistry, PresetSource};

/// Convert seconds since the Unix epoch (1970-01-01 00:00:00 UTC) to a UTC
/// (year, month, day) triple. Uses Howard Hinnant's `days_from_civil` algorithm
/// in reverse so we don't pull in `chrono`/`time` for one calendar conversion.
///
/// The input is signed so negative values (pre-1970) round-trip correctly; the
/// output month is in 1..=12 and day is in 1..=31.
fn unix_epoch_to_utc_date(secs: i64) -> (i64, u32, u32) {
    const SECS_PER_DAY: i64 = 86_400;
    let days = secs.div_euclid(SECS_PER_DAY);
    // Howard Hinnant's algorithm: civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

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

    // Load from --media flag, start loopback by default, or fall back to demo mode
    if let Some(ref path) = cli.media {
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
                let file_path = path.to_string_lossy().to_string();
                state.set_playlist(vec![file_path.clone()]);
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
    } else {
        // Default: loopback capture
        if let Err(e) = engine.start_loopback() {
            tracing::error!("Failed to start loopback: {}", e);
            state.transition(AppState::Playing);
            state.is_loopback = false;
            state.is_demo = true;
            state.demo_message_frames_remaining = 180;
            tracing::info!("No audio device available — running in demo mode");
        } else {
            state.transition(AppState::Playing);
            state.is_loopback = true;
            tracing::info!("Loopback capture started");
        }
    }

    // Initialize FFT processing components
    let mut fft_processor = FFTProcessor::new(FFT_SIZE);
    let mut spectrum_copy = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
    let mut current_sample_rate = engine.sample_rate() as f32;
    let mut band_config = bands::default_band_config(FFT_SIZE, current_sample_rate);
    let mut beat_detector = BeatDetector::new(0.3, 120);

    // EQ bin centers (pre-computed, 512 logarithmically-spaced frequencies 20Hz-16kHz)
    let eq_centers = EqBinCenters::new();
    let mut linear_centers = LinearBinCenters::new(current_sample_rate, current_sample_rate / 4.0);
    // Per-frame state for smoothed EQ bins and global rolling max normalization
    let mut prev_eq_bins = [0.0f32; NUM_EQ_BINS];
    let mut eq_rolling_max: f32 = 0.0;

    let mut prev_linear_bins_l = [0.0f32; NUM_EQ_BINS];
    let mut prev_linear_bins_r = [0.0f32; NUM_EQ_BINS];
    let mut linear_rolling_max_l: f32 = 0.0;
    let mut linear_rolling_max_r: f32 = 0.0;

    let mut prev_milkdrop_bins_l = [0.0f32; NUM_EQ_BINS];
    let mut prev_milkdrop_bins_r = [0.0f32; NUM_EQ_BINS];
    let mut milkdrop_rolling_max_l: f32 = 0.0;
    let mut milkdrop_rolling_max_r: f32 = 0.0;

    // Persistent state for Winamp/MilkDrop custom sound analysis
    let mut milkdrop_bass_avg = 1.0f32;
    let mut milkdrop_mid_avg = 1.0f32;
    let mut milkdrop_treble_avg = 1.0f32;
    let mut milkdrop_bass_long_avg = 1.0f32;
    let mut milkdrop_mid_long_avg = 1.0f32;
    let mut milkdrop_treble_long_avg = 1.0f32;
    let mut milkdrop_frame_count = 0usize;

    // Auto-detect terminal size at startup
    let (term_cols, term_rows) = crossterm::terminal::size().unwrap_or((120, 40));
    let grid_w = (term_cols as u32).max(1);
    let grid_h = (term_rows as u32).max(1);

    // Auto-scale target resolution based on terminal grid size to preserve aspect ratio
    let scale = cli.scale.clamp(1, 8);
    let cell_aspect_ratio = 0.5f32;
    let width = grid_w * scale;
    let height = ((grid_h as f32 * scale as f32) / cell_aspect_ratio).round() as u32;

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

    let render_config = Arc::new(Mutex::new(RenderConfig {
        width,
        height,
        grid_width: grid_w,
        grid_height: grid_h,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed,
        grid_refresh_rate: refresh_rate,
    }));

    // Initialize GPU renderer (headless wgpu)
    let startup_config = render_config.lock().expect("failed to lock render_config for GPU/transport init").clone();
    let mut gpu_renderer = match pollster::block_on(
        GpuRenderer::new(&startup_config)
    ) {
        Ok(renderer) => renderer,
        Err(e) => {
            tracing::error!("Failed to initialize GPU renderer: {:?}", e);
            return;
        }
    };

    // Initialize terminal transport
    let mut transport = Transport::new(&startup_config);
    tracing::info!(
        "Terminal: {}",
        t_viz::transport::capabilities_string(transport.capabilities())
    );

    // Pre-allocated pixel buffer for GPU readback to avoid per-frame allocations
    let mut pixel_buffer = vec![0u8; (gpu_renderer.config.width * gpu_renderer.config.height * 4) as usize];

    // Create EffectRegistry and register built-in presets
    let mut registry = EffectRegistry::new();

    if !cli.no_builtins {
        registry.register_builtin("Equaliser Bars", PresetSource::BuiltInEqualiser);
        registry.register_builtin("Spectrogram", PresetSource::BuiltInSpectrogram);
    }

    // D-05: Pass --dev-mode flag to effect registry for info bar surfacing
    registry.set_dev_mode(cli.dev_mode);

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
            if let Some(json_name) = t_viz::shaders::loader::try_extract_json_name(&preset_path) {
                name = json_name;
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
            if let Some(json_name) = t_viz::shaders::loader::try_extract_json_name(path) {
                name = json_name;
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
            Arc::clone(&render_config),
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

        let (mut last_term_cols, mut last_term_rows) = {
            let cfg = render_config.lock().expect("failed to lock render_config for resize snapshot").clone();
            (cfg.grid_width, cfg.grid_height)
        };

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

            // Decrement demo message display timer
            if state.demo_message_frames_remaining > 0 {
                state.demo_message_frames_remaining = state.demo_message_frames_remaining.saturating_sub(1);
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
                    let resize_w = new_cols.max(1);
                    let resize_h = new_rows.max(1);
                    tracing::info!("Terminal resized: {}x{}", cols, rows);
                    transport.resize(resize_w, resize_h);
                    if let Err(e) = gpu_renderer.resize(resize_w, resize_h, scale) {
                        tracing::error!("GPU resize failed: {:?}", e);
                    }
                    if let Ok(mut cfg) = render_config.lock() {
                        cfg.grid_width = resize_w;
                        cfg.grid_height = resize_h;
                        cfg.width = resize_w * scale;
                        cfg.height = ((resize_h as f32 * scale as f32) / cell_aspect_ratio).round() as u32;
                    }
                    pixel_buffer.resize((gpu_renderer.config.width * gpu_renderer.config.height * 4) as usize, 0);
                }
            }

            if let Some(key_event) = key_event {
                match key_event {
                    KeyEvent::PlayPause => {
                        if state.is_loopback {
                            // No-Op: cannot pause a live stream
                        } else if state.app_state == AppState::Playing {
                            engine.pause();
                            state.transition(AppState::Paused);
                        } else if state.app_state == AppState::Paused {
                            if engine.track_ended() {
                                let _ = engine.seek(std::time::Duration::ZERO);
                                state.elapsed = std::time::Duration::ZERO;
                            }
                            if let Err(e) = engine.play() {
                                tracing::error!("Failed to resume playback: {}", e);
                            }
                            state.transition(AppState::Playing);
                        } else if state.app_state == AppState::Loading {
                            state.transition(AppState::Playing);
                        }
                    }
                    KeyEvent::Stop => {
                        if state.is_loopback {
                            engine.stop();
                            state.is_loopback = false;
                            state.is_demo = true;
                            state.demo_message_frames_remaining = 60;
                            tracing::info!("Loopback stopped — switching to demo mode");
                        } else {
                            engine.stop();
                            state.transition(AppState::Loading);
                        }
                    }
                    KeyEvent::Quit => {
                        state.transition(AppState::Quitting);
                        break 'running;
                    }
                    KeyEvent::SeekForward => {
                        if state.is_loopback {
                            // No-Op: cannot seek a live stream
                        } else {
                            let seek_delta = Duration::from_secs(5);
                            let new_pos = state.elapsed.saturating_add(seek_delta);
                            match engine.seek(new_pos) {
                                Err(e) => {
                                    tracing::error!("Seek forward failed: {}", e);
                                }
                                Ok(actual_pos) => {
                                    state.elapsed = actual_pos;
                                    tracing::info!("Seek forward {}s → position: {:?}", seek_delta.as_secs(), actual_pos);
                                }
                            }
                        }
                    }
                    KeyEvent::SeekBackward => {
                        if state.is_loopback {
                            // No-Op: cannot seek a live stream
                        } else {
                            let seek_delta = Duration::from_secs(5);
                            let new_pos = state.elapsed.saturating_sub(seek_delta);
                            match engine.seek(new_pos) {
                                Err(e) => {
                                    tracing::error!("Seek backward failed: {}", e);
                                }
                                Ok(actual_pos) => {
                                    state.elapsed = actual_pos;
                                    tracing::info!("Seek backward {}s → position: {:?}", seek_delta.as_secs(), actual_pos);
                                }
                            }
                        }
                    }
                    KeyEvent::NextTrack => {
                        if state.is_loopback {
                            // No-Op: cannot navigate a live stream
                        } else if state.has_playlist() {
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
                                        state.transition(AppState::Paused);
                                    }
                                }
                            }
                        }
                    }
                    KeyEvent::PreviousTrack => {
                        if state.is_loopback {
                            // No-Op: cannot navigate a live stream
                        } else if state.has_playlist() {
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
                                        state.transition(AppState::Paused);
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
                        let transition_ms = gpu_renderer.config.transition_speed.transition_duration_ms();
                        gpu_renderer.handle_preset_switch(old_index, state.current_preset, transition_ms / 1000.0);
                        trigger_prefetch_for_current(&gpu_renderer, &state);
                    }
                    KeyEvent::PresetNext => {
                        let old_index = gpu_renderer.active_effect_index();
                        state.cycle_preset_with_shuffle();
                        gpu_renderer.activate_effect(state.current_preset);
                        let transition_ms = gpu_renderer.config.transition_speed.transition_duration_ms();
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
                let transition_ms = gpu_renderer.config.transition_speed.transition_duration_ms();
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
                            state.transition(AppState::Paused);
                        }
                    }
                } else {
                    tracing::info!("No more tracks in playlist — pausing playback");
                    engine.stop();
                    state.transition(AppState::Paused);
                }
            }

            // Process FFT if playing or paused
            if state.is_visualizing() {
                // Update sample rate / configuration dynamically if changed
                let sample_rate = engine.sample_rate() as f32;
                if (sample_rate - current_sample_rate).abs() > 1.0 {
                    current_sample_rate = sample_rate;
                    band_config = bands::default_band_config(FFT_SIZE, sample_rate);
                    linear_centers = LinearBinCenters::new(sample_rate, sample_rate / 4.0);
                }

                // Read samples from the dedicated FFT snapshot buffer (updated by
                // the decode thread each cycle — never shares a buffer with cpal)
                let fft_buf = engine.player_fft_buffer();

                // Single lock — captures consistent snapshot of FFT buffer
                // Replaces triple-lock pattern: samples copy, waveform copy, RMS computation
                let (left_samples, right_samples, waveform, left_waveform, right_waveform, rms_l, rms_r) = {
                    let guard = fft_buf.lock().unwrap_or_else(|e| e.into_inner());
                    let channels = engine.channels() as usize;
                    let n = guard.len();

                    // 1. De-interleave samples for Left/Right FFT processing
                    let mut left_samples = [0.0f32; FFT_SIZE];
                    let mut right_samples = [0.0f32; FFT_SIZE];

                    if channels == 2 {
                        let to_copy = n.min(FFT_SIZE * 2);
                        let start_idx = n.saturating_sub(to_copy);
                        let pairs = (to_copy / 2).min(FFT_SIZE);
                        for i in 0..pairs {
                            left_samples[i] = guard[start_idx + i * 2];
                            right_samples[i] = guard[start_idx + i * 2 + 1];
                        }
                    } else {
                        let to_copy = n.min(FFT_SIZE);
                        let start_idx = n.saturating_sub(to_copy);
                        for i in 0..to_copy {
                            left_samples[i] = guard[start_idx + i];
                            right_samples[i] = guard[start_idx + i];
                        }
                    }

                    // 2. De-interleave waveform data
                    let mut waveform = [0.0f32; 512];
                    let mut left_waveform = [0.0f32; 512];
                    let mut right_waveform = [0.0f32; 512];

                    if channels == 2 {
                        let to_copy = n.min(1024);
                        let start_idx = n.saturating_sub(to_copy);
                        let pairs = (to_copy / 2).min(512);
                        for i in 0..pairs {
                            left_waveform[i] = guard[start_idx + i * 2];
                            right_waveform[i] = guard[start_idx + i * 2 + 1];
                            waveform[i] = (left_waveform[i] + right_waveform[i]) * 0.5;
                        }
                    } else {
                        let to_copy = n.min(512);
                        let start_idx = n.saturating_sub(to_copy);
                        for i in 0..to_copy {
                            left_waveform[i] = guard[start_idx + i];
                            right_waveform[i] = guard[start_idx + i];
                            waveform[i] = guard[start_idx + i];
                        }
                    }

                    // 3. Compute RMS
                    let sample_len = guard.len();
                    let (rms_l, rms_r) = if sample_len >= 2 {
                        let count = sample_len / 2;
                        let mut sum_l = 0.0f32;
                        let mut sum_r = 0.0f32;
                        for i in 0..count {
                            sum_l += guard[i * 2] * guard[i * 2];
                            sum_r += guard[i * 2 + 1] * guard[i * 2 + 1];
                        }
                        ((sum_l / count as f32).sqrt(), (sum_r / count as f32).sqrt())
                    } else {
                        let sum: f32 = guard.iter().map(|s| s * s).sum();
                        let rms = if sample_len > 0 { (sum / sample_len as f32).sqrt() } else { 0.0 };
                        (rms, rms)
                    };

                    (left_samples, right_samples, waveform, left_waveform, right_waveform, rms_l, rms_r)
                }; // guard dropped here — buffer is unlocked

                // Run FFT sequentially for Left and Right channels, copying out to prevent overwrite
                let mut left_spectrum = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
                let left_spectrum_ref = fft_processor.process(&left_samples);
                let copy_len_l = left_spectrum_ref.len().min(left_spectrum.len());
                left_spectrum[..copy_len_l].copy_from_slice(&left_spectrum_ref[..copy_len_l]);

                let mut right_spectrum = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
                let right_spectrum_ref = fft_processor.process(&right_samples);
                let copy_len_r = right_spectrum_ref.len().min(right_spectrum.len());
                right_spectrum[..copy_len_r].copy_from_slice(&right_spectrum_ref[..copy_len_r]);

                // Compute average spectrum for mono features
                for i in 0..spectrum_copy.len() {
                    spectrum_copy[i] = rustfft::num_complex::Complex::new(
                        (left_spectrum[i].re + right_spectrum[i].re) * 0.5,
                        (left_spectrum[i].im + right_spectrum[i].im) * 0.5,
                    );
                }

                let bands_energy = bands::compute_band_energy(&spectrum_copy, &band_config, fft_processor.band_history_mut());

                // Retrieve temporal attack/decay coefficients if active effect is a MilkDrop preset
                let (fft_attack, fft_decay) = if let Ok(ref mut registry_opt) = gpu_renderer.effects.lock() {
                    if let Some(ref mut registry) = **registry_opt {
                        if let Ok(effect) = registry.get_or_compile_effect(registry.active, &gpu_renderer.device, &gpu_renderer.config) {
                            effect.get_fft_attack_decay()
                        } else {
                            (0.15, 0.15)
                        }
                    } else {
                        (0.15, 0.15)
                    }
                } else {
                    (0.15, 0.15)
                };

                let dt = delta.as_secs_f32();
                // Convert time constants (in seconds) to frame-rate adjusted coefficients.
                // Using standard first-order low-pass (EMA) time constant formula:
                // factor = 1.0 - exp(-dt / time_constant)
                let attack_coeff = if fft_attack > 0.0 {
                    1.0 - (-dt / fft_attack).exp()
                } else {
                    1.0
                };
                let decay_coeff = if fft_decay > 0.0 {
                    1.0 - (-dt / fft_decay).exp()
                } else {
                    1.0
                };

                // Map raw average FFT spectrum to 512 EQ-style bins (for built-in visualizers)
                let bins = eq_centers.process(
                    &spectrum_copy,
                    sample_rate,
                    &mut prev_eq_bins,
                    0.35,
                    0.35,       // EMA smooth factor (attack/decay identical for standard)
                    &mut eq_rolling_max,
                    0.99,       // Rolling max decay per frame (responsive adaptation)
                    cli.gain,
                    false,
                    1.0,
                );

                // Map raw FFT spectrum to 512 linear EQ-style bins (for external shaders)
                let left_linear_bins = linear_centers.process(
                    &left_spectrum,
                    sample_rate,
                    &mut prev_linear_bins_l,
                    0.35,
                    0.35,
                    &mut linear_rolling_max_l,
                    0.99,
                    cli.gain,
                    true,
                    1.0,
                    false, // use_equalization
                    true,  // normalize
                );
                let right_linear_bins = linear_centers.process(
                    &right_spectrum,
                    sample_rate,
                    &mut prev_linear_bins_r,
                    0.35,
                    0.35,
                    &mut linear_rolling_max_r,
                    0.99,
                    cli.gain,
                    true,
                    1.0,
                    false, // use_equalization
                    true,  // normalize
                );

                // Map raw FFT spectrum to 512 linear equalized bins for MilkDrop.
                // project-m (MilkdropFFT.cpp) applies the equalization curve directly
                // to |spectrumData[i]| without any normalization, so we use gain=1.0 here.
                let left_milkdrop_bins = linear_centers.process(
                    &left_spectrum,
                    sample_rate,
                    &mut prev_milkdrop_bins_l,
                    attack_coeff,
                    decay_coeff,
                    &mut milkdrop_rolling_max_l,
                    0.99,
                    cli.gain * 32.0,
                    false, // use_db = false (MilkDrop uses linear scale)
                    10.0,  // clamp_val (un-normalized peaks allowed)
                    true,  // use_equalization
                    false, // normalize = false (MilkDrop spectrum bins are un-normalized)
                );
                let right_milkdrop_bins = linear_centers.process(
                    &right_spectrum,
                    sample_rate,
                    &mut prev_milkdrop_bins_r,
                    attack_coeff,
                    decay_coeff,
                    &mut milkdrop_rolling_max_r,
                    0.99,
                    cli.gain * 32.0,
                    false, // use_db = false
                    10.0,  // clamp_val
                    true,  // use_equalization
                    false, // normalize = false
                );

                // Perform Winamp/MilkDrop custom sound analysis
                milkdrop_frame_count += 1;

                // 1. Mono averaged equalized linear bins
                let mut mono_milkdrop_bins = [0.0f32; 512];
                for i in 0..512 {
                    mono_milkdrop_bins[i] = (left_milkdrop_bins[i] + right_milkdrop_bins[i]) * 0.5;
                }

                // 2. Sum bands (only bottom half of spectrum is split into 3 bands)
                let imm_bass: f32 = mono_milkdrop_bins[0..85].iter().sum();
                let imm_mid: f32 = mono_milkdrop_bins[85..170].iter().sum();
                let imm_treble: f32 = mono_milkdrop_bins[170..256].iter().sum();

                // 3. Dynamic temporal attack/decay rates
                let rate_bass = (if imm_bass > milkdrop_bass_avg { 0.2f32 } else { 0.5f32 }).powf(30.0 * dt);
                let rate_mid = (if imm_mid > milkdrop_mid_avg { 0.2f32 } else { 0.5f32 }).powf(30.0 * dt);
                let rate_treble = (if imm_treble > milkdrop_treble_avg { 0.2f32 } else { 0.5f32 }).powf(30.0 * dt);

                let rate_long = (if milkdrop_frame_count < 50 { 0.9f32 } else { 0.992f32 }).powf(30.0 * dt);

                // 4. Smooth averages
                milkdrop_bass_avg = milkdrop_bass_avg * rate_bass + imm_bass * (1.0 - rate_bass);
                milkdrop_mid_avg = milkdrop_mid_avg * rate_mid + imm_mid * (1.0 - rate_mid);
                milkdrop_treble_avg = milkdrop_treble_avg * rate_treble + imm_treble * (1.0 - rate_treble);

                milkdrop_bass_long_avg = milkdrop_bass_long_avg * rate_long + imm_bass * (1.0 - rate_long);
                milkdrop_mid_long_avg = milkdrop_mid_long_avg * rate_long + imm_mid * (1.0 - rate_long);
                milkdrop_treble_long_avg = milkdrop_treble_long_avg * rate_long + imm_treble * (1.0 - rate_long);

                // 5. Relative values
                let bass_rel = if milkdrop_bass_long_avg.abs() < 0.001 { 1.0f32 } else { imm_bass / milkdrop_bass_long_avg };
                let mid_rel = if milkdrop_mid_long_avg.abs() < 0.001 { 1.0f32 } else { imm_mid / milkdrop_mid_long_avg };
                let treble_rel = if milkdrop_treble_long_avg.abs() < 0.001 { 1.0f32 } else { imm_treble / milkdrop_treble_long_avg };

                let bass_att = if milkdrop_bass_long_avg.abs() < 0.001 { 1.0f32 } else { milkdrop_bass_avg / milkdrop_bass_long_avg };
                let mid_att = if milkdrop_mid_long_avg.abs() < 0.001 { 1.0f32 } else { milkdrop_mid_avg / milkdrop_mid_long_avg };
                let treble_att = if milkdrop_treble_long_avg.abs() < 0.001 { 1.0f32 } else { milkdrop_treble_avg / milkdrop_treble_long_avg };

                let total_energy_rel = bass_rel + mid_rel + treble_rel;
                let total_energy_att = bass_att + mid_att + treble_att;

                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default();
                let secs = now.as_secs();
                let nanos = now.subsec_nanos() as f32 / 1_000_000_000.0;
                let (year, month, day) = unix_epoch_to_utc_date(secs as i64);
                let seconds_since_midnight =
                    (secs % 86400) as f32 + nanos;
                let i_date = [
                    year as f32,
                    month as f32,
                    day as f32,
                    seconds_since_midnight,
                ];

                let is_milkdrop = if let Ok(ref mut active_effect) = gpu_renderer.effects.lock() {
                    if let Some(ref mut registry) = **active_effect {
                        if let Ok(effect) = registry.get_or_compile_effect(registry.active, &gpu_renderer.device, &gpu_renderer.config) {
                            effect.is_milkdrop()
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };

                let mut features = AudioFeatures::from_band_energy(&bands_energy)
                    .with_bins(bins)
                    .with_linear_bins(left_linear_bins, right_linear_bins)
                    .with_milkdrop_bins(left_milkdrop_bins, right_milkdrop_bins)
                    .with_waveforms(waveform, left_waveform, right_waveform)
                    .with_i_audio_level(rms_l, rms_r)
                    .with_i_date(i_date);

                if is_milkdrop {
                    features.bass_rel = bass_rel;
                    features.mid_rel = mid_rel;
                    features.treble_rel = treble_rel;
                    features.total_energy_rel = total_energy_rel;
                    features = features.with_milkdrop_attenuation(bass_att, mid_att, treble_att, total_energy_att);
                } else {
                    features = features.with_milkdrop_attenuation(features.bass, features.mid, features.treble, features.total_energy);
                }

                let is_beat = beat_detector.detect(&features);
                features = features.with_beat(is_beat);

                // Drain FFT buffer after processing — prevents stale sample feedback loop
                // when loopback stream stops (e.g. external app closed). The stream callback
                // refills the buffer each frame while active; when it stops the buffer
                // drains to empty and visualizers correctly show silence.
                if let Ok(mut fb) = fft_buf.lock() {
                    fb.clear();
                }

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
                    gpu_renderer.map_current_write_buffer();

                    match gpu_renderer.readback_pixels(&mut pixel_buffer) {
                        Ok(()) => {
                            convert::pixels_to_grid(
                                &pixel_buffer,
                                gpu_renderer.config.width,
                                gpu_renderer.config.height,
                                &mut transport.grid,
                                &transport.capabilities,
                                &transport.glyph_renderer,
                            );
                            let filename = if state.is_loopback {
                                "Loopback Audio"
                            } else if state.is_demo {
                                "Demo Mode"
                            } else {
                                state.current_file.as_deref().unwrap_or("Demo Mode")
                            };
                            let play_state = if state.is_loopback { ">" } else {
                                match state.app_state {
                                    AppState::Playing => ">",
                                    AppState::Paused => "||",
                                    _ => ">>",
                                }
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
                            // D-05: Get preset skipped reason from registry for dev-mode info bar surfacing
                            let preset_skipped_reason = if cli.dev_mode {
                                let effects = gpu_renderer.get_effects_clone();
                                let mut guard = effects.lock().unwrap();
                                if let Some(ref mut registry) = *guard {
                                    registry.take_preset_skipped_reason()
                                } else {
                                    None
                                }
                            } else {
                                None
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
                                preset_skipped_reason.as_deref(),
                                state.is_loopback,
                                state.is_demo,
                                state.demo_message_frames_remaining,
                            );
                            let _ = output::write_grid(
                                &transport.grid,
                                Some(&transport.previous_grid),
                                &mut transport.stdout,
                            );
                            std::mem::swap(&mut transport.grid, &mut transport.previous_grid);
                        }
                        Err(GpuError::NotReady) => {
                            // First frame or resize transition - skip rendering this frame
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

            // Frame rate limiting (target user-configured FPS)
            let target_frame_time = std::time::Duration::from_micros(1_000_000 / refresh_rate as u64);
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

#[cfg(test)]
mod tests {
    use super::unix_epoch_to_utc_date;

    #[test]
    fn test_unix_epoch_to_utc_date_epoch() {
        // 1970-01-01 00:00:00 UTC is exactly the epoch
        assert_eq!(unix_epoch_to_utc_date(0), (1970, 1, 1));
    }

    #[test]
    fn test_unix_epoch_to_utc_date_known_dates() {
        // Some well-known epoch seconds mapped to UTC calendar dates
        // 2000-01-01 00:00:00 UTC = 946684800
        assert_eq!(unix_epoch_to_utc_date(946_684_800), (2000, 1, 1));
        // 2024-02-29 12:34:56 UTC = 1709205296 (leap year, leap day)
        assert_eq!(unix_epoch_to_utc_date(1_709_205_296), (2024, 2, 29));
        // 2026-06-02 18:30:00 UTC = 1780434600
        assert_eq!(unix_epoch_to_utc_date(1_780_434_600), (2026, 6, 2));
    }

    #[test]
    fn test_unix_epoch_to_utc_date_rollover_boundaries() {
        // 2024-02-28 23:59:59 UTC = 1709164799
        assert_eq!(unix_epoch_to_utc_date(1_709_164_799), (2024, 2, 28));
        // 2024-02-29 00:00:00 UTC (leap day) = 1709164800
        assert_eq!(unix_epoch_to_utc_date(1_709_164_800), (2024, 2, 29));
        // 2024-02-29 23:59:59 UTC = 1709251199
        assert_eq!(unix_epoch_to_utc_date(1_709_251_199), (2024, 2, 29));
        // 2024-03-01 00:00:00 UTC = 1709251200
        assert_eq!(unix_epoch_to_utc_date(1_709_251_200), (2024, 3, 1));
        // 2024-12-31 23:59:59 UTC = 1735689599
        assert_eq!(unix_epoch_to_utc_date(1_735_689_599), (2024, 12, 31));
        // 2025-01-01 00:00:00 UTC = 1735689600
        assert_eq!(unix_epoch_to_utc_date(1_735_689_600), (2025, 1, 1));
    }
}
