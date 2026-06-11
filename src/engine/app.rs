use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::audio::{duration_from_format, parse_m3u, scan_audio_files};
use crate::config::Cli;
use crate::controls::input::{KeyEvent, KeyboardInput};
use crate::controls::TerminalGuard;
use crate::engine::state::{AppState, EngineState, PresetRepeatMode};
use crate::engine::Engine;
use crate::fft::bands;
use crate::fft::eq_bins::{EqBinCenters, LinearBinCenters, FFT_SIZE, NUM_EQ_BINS};
use crate::fft::features::{AudioFeatures, BeatDetector};
use crate::fft::processor::FFTProcessor;
use crate::renderer::{GpuError, GpuRenderer, RenderConfig, TransitionSpeed};
use crate::shaders::{clear_error_log, write_error_entry};
use crate::shaders::loader::discover_shaders_with_check;
use crate::shaders::HotReloadHandler;
use crate::shaders::hot_reload::watch_shader_directory;
use crate::shaders::ShaderFormat;
use crate::transport::convert;
use crate::transport::output;
use crate::transport::render_info_bar;
use crate::transport::Transport;
use crate::vis::{EffectRegistry, PresetSource};

/// Convert seconds since the Unix epoch (1970-01-01 00:00:00 UTC) to a UTC
/// (year, month, day) triple. Uses Howard Hinnant's `days_from_civil` algorithm
/// in reverse so we don't pull in `chrono`/`time` for one calendar conversion.
pub(crate) fn unix_epoch_to_utc_date(secs: i64) -> (i64, u32, u32) {
    const SECS_PER_DAY: i64 = 86_400;
    let days = secs.div_euclid(SECS_PER_DAY);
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

pub struct VisualizerApp {
    cli: Cli,
    keyboard: KeyboardInput,
    _guard: TerminalGuard,
    engine: Engine,
    state: EngineState,
    fft_processor: FFTProcessor,
    spectrum_copy: Vec<rustfft::num_complex::Complex<f32>>,
    left_spectrum: Vec<rustfft::num_complex::Complex<f32>>,
    right_spectrum: Vec<rustfft::num_complex::Complex<f32>>,
    current_sample_rate: f32,
    band_config: crate::fft::bands::BandConfig,
    beat_detector: BeatDetector,
    eq_centers: EqBinCenters,
    linear_centers: LinearBinCenters,
    prev_eq_bins: [f32; NUM_EQ_BINS],
    eq_rolling_max: f32,
    prev_linear_bins_l: [f32; NUM_EQ_BINS],
    prev_linear_bins_r: [f32; NUM_EQ_BINS],
    linear_rolling_max_l: f32,
    linear_rolling_max_r: f32,
    prev_milkdrop_bins_l: [f32; NUM_EQ_BINS],
    prev_milkdrop_bins_r: [f32; NUM_EQ_BINS],
    milkdrop_rolling_max_l: f32,
    milkdrop_rolling_max_r: f32,
    milkdrop_bass_avg: f32,
    milkdrop_mid_avg: f32,
    milkdrop_treble_avg: f32,
    milkdrop_bass_long_avg: f32,
    milkdrop_mid_long_avg: f32,
    milkdrop_treble_long_avg: f32,
    milkdrop_frame_count: usize,
    render_config: Arc<Mutex<RenderConfig>>,
    gpu_renderer: GpuRenderer,
    transport: Transport,
    pixel_buffer: Vec<u8>,
    shared_state: Arc<Mutex<EngineState>>,
    _watcher: Option<notify::RecommendedWatcher>,
}

impl VisualizerApp {
    pub fn new(cli: Cli) -> Result<Self, Box<dyn std::error::Error>> {
        // Setup terminal with RAII guard — cleanup always runs on Drop
        let keyboard = KeyboardInput::new();
        let guard = TerminalGuard::new()?;

        // Initialize engine
        let mut engine = Engine::new();
        let mut state = EngineState::new();

        // Preset auto-advance interval (PRES-01)
        let preset_interval = Duration::from_secs(cli.preset_interval);
        state.preset_interval = preset_interval;

        // Load from --media flag, start loopback by default, or fall back to demo mode
        if let Some(ref path) = cli.media {
            let path = std::fs::canonicalize(path).map_err(|e| {
                format!("Failed to resolve path '{}': {}", path.display(), e)
            })?;

            if !path.exists() {
                return Err(format!("Specified path does not exist: {}", path.display()).into());
            }

            if path.is_dir() {
                let files = scan_audio_files(&path, true);
                if files.is_empty() {
                    return Err(format!("No supported audio files found in folder: {}", path.display()).into());
                }
                state.set_playlist(files);
                let first = state.playlist[0].clone();
                state.current_file = Some(first.clone());
                let format = engine.load(&first)?;
                state.track_duration = duration_from_format(&format);
                state.track_format = Some(format);
                state.track_meta = engine.get_track_meta();
                state.transition(AppState::Playing);
                engine.play()?;
            } else {
                let ext = path.extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default();

                if ext == "m3u" || ext == "m3u8" {
                    let files = parse_m3u(&path);
                    if files.is_empty() {
                        return Err(format!("No valid audio files found in playlist: {}", path.display()).into());
                    }
                    state.set_playlist(files);
                    let first = state.playlist[0].clone();
                    state.current_file = Some(first.clone());
                    let format = engine.load(&first)?;
                    state.track_duration = duration_from_format(&format);
                    state.track_format = Some(format);
                    state.track_meta = engine.get_track_meta();
                    state.transition(AppState::Playing);
                    engine.play()?;
                } else {
                    let file_path = path.to_string_lossy().to_string();
                    state.set_playlist(vec![file_path.clone()]);
                    state.current_file = Some(file_path.clone());
                    let format = engine.load(&file_path)?;
                    state.track_duration = duration_from_format(&format);
                    state.track_format = Some(format);
                    state.track_meta = engine.get_track_meta();
                    state.transition(AppState::Playing);
                    engine.play()?;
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
        let fft_processor = FFTProcessor::new(FFT_SIZE);
        let spectrum_copy = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
        let left_spectrum = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
        let right_spectrum = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
        let current_sample_rate = engine.sample_rate() as f32;
        let band_config = bands::default_band_config(FFT_SIZE, current_sample_rate);
        let beat_detector = BeatDetector::new(0.3, 120);

        // EQ bin centers
        let eq_centers = EqBinCenters::new();
        let linear_centers = LinearBinCenters::new(current_sample_rate, current_sample_rate / 4.0);

        // Auto-detect terminal size at startup
        let (term_cols, term_rows) = crossterm::terminal::size().unwrap_or((120, 40));
        let grid_w = (term_cols as u32).max(1);
        let grid_h = (term_rows as u32).max(1);

        // Auto-scale target resolution based on terminal grid size to preserve aspect ratio
        let scale = cli.scale.clamp(1, 8);
        let cell_aspect_ratio = 0.5f32;
        let width = grid_w * scale;
        let height = ((grid_h as f32 * scale as f32) / cell_aspect_ratio).round() as u32;

        let transition_speed = match cli.transition_speed.as_str() {
            "slow" => TransitionSpeed::Slow,
            "fast" => TransitionSpeed::Fast,
            _ => TransitionSpeed::Standard,
        };

        let refresh_rate = cli.refresh_rate.clamp(10, 60);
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
        let startup_config = render_config.lock().expect("failed to lock render_config").clone();
        let mut gpu_renderer = pollster::block_on(GpuRenderer::new(&startup_config))?;

        // Initialize terminal transport
        let transport = Transport::new(&startup_config);
        tracing::info!("Terminal: {}", crate::transport::capabilities_string(transport.capabilities()));

        let pixel_buffer = vec![0u8; (gpu_renderer.config.width * gpu_renderer.config.height * 4) as usize];

        // Create EffectRegistry and register built-in presets
        let mut registry = EffectRegistry::new();
        if !cli.no_builtins {
            registry.register_builtin("Equaliser Bars", PresetSource::BuiltInEqualiser);
            registry.register_builtin("Spectrogram", PresetSource::BuiltInSpectrogram);
        }
        registry.set_dev_mode(cli.dev_mode);
        gpu_renderer.set_effect_registry(registry);

        // Load external presets
        let mut skipped_presets: Vec<(String, String)> = Vec::new();
        let preset_path = PathBuf::from(&cli.preset);
        if preset_path.is_file() {
            if let Ok(content) = std::fs::read_to_string(&preset_path) {
                let format = crate::shaders::loader::detect_format(&preset_path, &content);
                let is_isf = crate::shaders::isf::extract_isf_block(&content).is_some();
                let diag = match format {
                    ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
                        crate::shaders::check_compatibility(&content, is_isf).err()
                    }
                    _ => None,
                };
                let format = if diag.is_some() { ShaderFormat::Incompatible } else { format };

                let mut name = preset_path.file_stem().and_then(|s| s.to_str()).unwrap_or("unknown").to_string();
                if let Some(json_name) = crate::shaders::loader::try_extract_json_name(&preset_path) {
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
                if let Some(json_name) = crate::shaders::loader::try_extract_json_name(path) {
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
        }

        // Write error log entries
        let _ = clear_error_log();
        state.skipped_presets_count = skipped_presets.len() as u32;
        state.skipped_message_frames_remaining = 60;
        for (name, reason) in &skipped_presets {
            let _ = write_error_entry(name, reason);
        }
        if !skipped_presets.is_empty() {
            tracing::info!("{} preset(s) skipped due to incompatibility", skipped_presets.len());
        }

        let shared_state = Arc::new(Mutex::new(EngineState::new()));
        gpu_renderer.set_engine_state(Arc::clone(&shared_state));

        // Start watcher
        let watcher = if preset_path.is_dir() || preset_path.is_file() {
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

        state.total_presets = gpu_renderer.effect_count();

        if preset_interval.as_secs() > 0 {
            tracing::info!("Preset auto-advance interval: {}s", preset_interval.as_secs());
        } else {
            tracing::info!("Preset auto-advance disabled (--preset-interval 0)");
        }

        Ok(Self {
            cli,
            keyboard,
            _guard: guard,
            engine,
            state,
            fft_processor,
spectrum_copy,
            left_spectrum,
            right_spectrum,
            current_sample_rate,
            band_config,
            beat_detector,
            eq_centers,
            linear_centers,
            prev_eq_bins: [0.0; NUM_EQ_BINS],
            eq_rolling_max: 0.0,
            prev_linear_bins_l: [0.0; NUM_EQ_BINS],
            prev_linear_bins_r: [0.0; NUM_EQ_BINS],
            linear_rolling_max_l: 0.0,
            linear_rolling_max_r: 0.0,
            prev_milkdrop_bins_l: [0.0; NUM_EQ_BINS],
            prev_milkdrop_bins_r: [0.0; NUM_EQ_BINS],
            milkdrop_rolling_max_l: 0.0,
            milkdrop_rolling_max_r: 0.0,
            milkdrop_bass_avg: 1.0,
            milkdrop_mid_avg: 1.0,
            milkdrop_treble_avg: 1.0,
            milkdrop_bass_long_avg: 1.0,
            milkdrop_mid_long_avg: 1.0,
            milkdrop_treble_long_avg: 1.0,
            milkdrop_frame_count: 0,
            render_config,
            gpu_renderer,
            transport,
            pixel_buffer,
            shared_state,
            _watcher: watcher,
        })
    }

    fn trigger_prefetch_for_current(
        gpu_renderer: &GpuRenderer,
        state: &EngineState,
        shared_state: &Arc<Mutex<EngineState>>,
    ) {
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
            Some(Arc::clone(shared_state)),
        );
        EffectRegistry::trigger_prefetch(
            effects_clone,
            prev_index,
            device_clone,
            config_clone,
            Some(Arc::clone(shared_state)),
        );
    }

    fn decrement_hot_reload_timer(&mut self) -> Option<String> {
        if self.cli.dev_mode {
            if let Ok(mut s) = self.shared_state.lock() {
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
            if let Ok(mut s) = self.shared_state.lock() {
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
        }
    }

    fn sync_effects_state(&mut self) {
        if let Ok(mut s) = self.shared_state.lock() {
            if s.effects_dirty {
                s.effects_dirty = false;
                self.state.total_presets = self.gpu_renderer.effect_count();
                if self.state.current_preset >= self.state.total_presets {
                    self.state.current_preset = 0;
                }
                self.gpu_renderer.activate_effect(self.state.current_preset);

                if self.state.preset_shuffle {
                    self.state.preset_shuffle_order = (0..self.state.total_presets).collect();
                    use rand::seq::SliceRandom;
                    self.state.preset_shuffle_order.shuffle(&mut rand::thread_rng());
                }

                let _ = self.gpu_renderer.clear_crossfade();
                Self::trigger_prefetch_for_current(&self.gpu_renderer, &self.state, &self.shared_state);
            }
        }
    }

    pub fn handle_inputs(&mut self) -> bool {
        let key_event = self.keyboard.poll();

        if let Some((cols, rows)) = self.keyboard.last_resize.take() {
            let new_cols = cols as u32;
            let new_rows = rows as u32;
            let (last_term_cols, last_term_rows) = {
                let cfg = self.render_config.lock().expect("failed to lock render_config").clone();
                (cfg.grid_width, cfg.grid_height)
            };
            if new_cols != last_term_cols || new_rows != last_term_rows {
                let resize_w = new_cols.max(1);
                let resize_h = new_rows.max(1);
                tracing::info!("Terminal resized: {}x{}", cols, rows);
                self.transport.resize(resize_w, resize_h);
                let scale = self.cli.scale.clamp(1, 8);
                if let Err(e) = self.gpu_renderer.resize(resize_w, resize_h, scale) {
                    tracing::error!("GPU resize failed: {:?}", e);
                }
                let cell_aspect_ratio = 0.5f32;
                if let Ok(mut cfg) = self.render_config.lock() {
                    cfg.grid_width = resize_w;
                    cfg.grid_height = resize_h;
                    cfg.width = resize_w * scale;
                    cfg.height = ((resize_h as f32 * scale as f32) / cell_aspect_ratio).round() as u32;
                }
                self.pixel_buffer.resize((self.gpu_renderer.config.width * self.gpu_renderer.config.height * 4) as usize, 0);
            }
        }

        if let Some(key_event) = key_event {
            match key_event {
                KeyEvent::PlayPause => {
                    if self.state.is_loopback {
                        // No-Op
                    } else if self.state.app_state == AppState::Playing {
                        self.engine.pause();
                        self.state.transition(AppState::Paused);
                    } else if self.state.app_state == AppState::Paused {
                        if self.engine.track_ended() {
                            let _ = self.engine.seek(Duration::ZERO);
                            self.state.elapsed = Duration::ZERO;
                        }
                        if let Err(e) = self.engine.play() {
                            tracing::error!("Failed to resume playback: {}", e);
                        }
                        self.state.transition(AppState::Playing);
                    } else if self.state.app_state == AppState::Loading {
                        self.state.transition(AppState::Playing);
                    }
                }
                KeyEvent::Stop => {
                    if self.state.is_loopback {
                        self.engine.stop();
                        self.state.is_loopback = false;
                        self.state.is_demo = true;
                        self.state.demo_message_frames_remaining = 60;
                        tracing::info!("Loopback stopped — switching to demo mode");
                    } else {
                        self.engine.stop();
                        self.state.transition(AppState::Loading);
                    }
                }
                KeyEvent::Quit => {
                    self.state.transition(AppState::Quitting);
                    return false;
                }
                KeyEvent::SeekForward => {
                    if self.state.is_loopback {
                        // No-Op
                    } else {
                        let seek_delta = Duration::from_secs(5);
                        let new_pos = self.state.elapsed.saturating_add(seek_delta);
                        match self.engine.seek(new_pos) {
                            Err(e) => {
                                tracing::error!("Seek forward failed: {}", e);
                            }
                            Ok(actual_pos) => {
                                self.state.elapsed = actual_pos;
                                tracing::info!("Seek forward {}s → position: {:?}", seek_delta.as_secs(), actual_pos);
                            }
                        }
                    }
                }
                KeyEvent::SeekBackward => {
                    if self.state.is_loopback {
                        // No-Op
                    } else {
                        let seek_delta = Duration::from_secs(5);
                        let new_pos = self.state.elapsed.saturating_sub(seek_delta);
                        match self.engine.seek(new_pos) {
                            Err(e) => {
                                tracing::error!("Seek backward failed: {}", e);
                            }
                            Ok(actual_pos) => {
                                self.state.elapsed = actual_pos;
                                tracing::info!("Seek backward {}s → position: {:?}", seek_delta.as_secs(), actual_pos);
                            }
                        }
                    }
                }
                KeyEvent::NextTrack => {
                    if self.state.is_loopback {
                        // No-Op
                    } else if self.state.has_playlist() {
                        if let Some(next_path) = self.state.next_track() {
                            tracing::info!("Next track: {}", next_path);
                            self.engine.stop();
                            self.state.current_file = Some(next_path.clone());
                            match self.engine.load(&next_path) {
                                Ok(format) => {
                                    self.state.track_duration = duration_from_format(&format);
                                    self.state.track_format = Some(format);
                                    self.state.track_meta = self.engine.get_track_meta();
                                    self.state.info_scroll = 0;
                                    self.state.transition(AppState::Playing);
                                    if let Err(e) = self.engine.play() {
                                        tracing::error!("Failed to play next track: {}", e);
                                    }
                                }
                                Err(e) => {
                                    tracing::error!("Failed to load next track: {}", e);
                                    self.state.transition(AppState::Paused);
                                }
                            }
                        }
                    }
                }
                KeyEvent::PreviousTrack => {
                    if self.state.is_loopback {
                        // No-Op
                    } else if self.state.has_playlist() {
                        if let Some(track_path) = self.state.previous_track() {
                            tracing::info!("Previous track: {}", track_path);
                            self.engine.stop();
                            self.state.current_file = Some(track_path.clone());
                            match self.engine.load(&track_path) {
                                Ok(format) => {
                                    self.state.track_duration = duration_from_format(&format);
                                    self.state.track_format = Some(format);
                                    self.state.track_meta = self.engine.get_track_meta();
                                    self.state.info_scroll = 0;
                                    self.state.transition(AppState::Playing);
                                    if let Err(e) = self.engine.play() {
                                        tracing::error!("Failed to play previous track: {}", e);
                                    }
                                }
                                Err(e) => {
                                    tracing::error!("Failed to load previous track: {}", e);
                                    self.state.transition(AppState::Paused);
                                }
                            }
                        }
                    }
                }
                KeyEvent::ToggleInfo => {
                    self.state.cycle_info_mode();
                }
                KeyEvent::ToggleShuffle => {
                    self.state.toggle_shuffle();
                    tracing::info!("Shuffle toggled: {}", self.state.shuffle);
                }
                KeyEvent::ToggleRepeat => {
                    self.state.cycle_repeat();
                    tracing::info!("Repeat mode: {:?}", self.state.repeat_mode);
                }
                KeyEvent::PresetShuffle => {
                    self.state.toggle_preset_shuffle();
                }
                KeyEvent::PresetLock => {
                    self.state.cycle_preset_repeat();
                    tracing::info!("Preset repeat mode: {:?}", self.state.preset_repeat_mode);
                }
                KeyEvent::PresetPrev => {
                    let old_index = self.gpu_renderer.active_effect_index();
                    self.state.cycle_preset_prev_with_shuffle();
                    self.gpu_renderer.activate_effect(self.state.current_preset);
                    let transition_ms = self.gpu_renderer.config.transition_speed.transition_duration_ms();
                    self.gpu_renderer.handle_preset_switch(old_index, self.state.current_preset, transition_ms / 1000.0);
                    Self::trigger_prefetch_for_current(&self.gpu_renderer, &self.state, &self.shared_state);
                }
                KeyEvent::PresetNext => {
                    let old_index = self.gpu_renderer.active_effect_index();
                    self.state.cycle_preset_with_shuffle();
                    self.gpu_renderer.activate_effect(self.state.current_preset);
                    let transition_ms = self.gpu_renderer.config.transition_speed.transition_duration_ms();
                    self.gpu_renderer.handle_preset_switch(old_index, self.state.current_preset, transition_ms / 1000.0);
                    Self::trigger_prefetch_for_current(&self.gpu_renderer, &self.state, &self.shared_state);
                }
            }
        }

        // Auto-advance presets
        let preset_interval = Duration::from_secs(self.cli.preset_interval);
        if self.state.app_state == AppState::Playing
            && preset_interval.as_secs() > 0
            && self.state.preset_repeat_mode != PresetRepeatMode::Off
            && self.state.last_preset_advance.elapsed() >= preset_interval
        {
            let old_index = self.gpu_renderer.active_effect_index();
            self.state.cycle_preset_with_shuffle();
            self.gpu_renderer.activate_effect(self.state.current_preset);
            let transition_ms = self.gpu_renderer.config.transition_speed.transition_duration_ms();
            self.gpu_renderer.handle_preset_switch(old_index, self.state.current_preset, transition_ms / 1000.0);
            tracing::info!(
                "Auto-advanced to preset {} ({})",
                self.state.current_preset,
                self.gpu_renderer.active_effect_name()
            );
            Self::trigger_prefetch_for_current(&self.gpu_renderer, &self.state, &self.shared_state);
        }

        // Auto-advance track
        if self.state.has_playlist() && self.engine.track_ended() {
            tracing::info!("Track ended — advancing to next track");
            if let Some(next_path) = self.state.next_track() {
                self.engine.stop();
                self.state.current_file = Some(next_path.clone());
                match self.engine.load(&next_path) {
                    Ok(format) => {
                        self.state.track_duration = duration_from_format(&format);
                        self.state.track_format = Some(format);
                        self.state.track_meta = self.engine.get_track_meta();
                        self.state.info_scroll = 0;
                        self.state.transition(AppState::Playing);
                        if let Err(e) = self.engine.play() {
                            tracing::error!("Failed to play next track: {}", e);
                        }
                    }
                    Err(e) => {
                        tracing::error!("Failed to load next track: {}", e);
                        self.state.transition(AppState::Paused);
                    }
                }
            } else {
                tracing::info!("No more tracks in playlist — pausing playback");
                self.engine.stop();
                self.state.transition(AppState::Paused);
            }
        }

        true
    }

    pub fn process_audio_frame(&mut self, dt: f32) -> Option<AudioFeatures> {
        let sample_rate = self.engine.sample_rate() as f32;
        if (sample_rate - self.current_sample_rate).abs() > 1.0 {
            self.current_sample_rate = sample_rate;
            self.band_config = bands::default_band_config(FFT_SIZE, sample_rate);
            self.linear_centers = LinearBinCenters::new(sample_rate, sample_rate / 4.0);
        }

        let fft_buf = self.engine.player_fft_buffer();

        let (left_samples, right_samples, waveform, left_waveform, right_waveform, rms_l, rms_r) = {
            let guard = fft_buf.lock().unwrap_or_else(|e| e.into_inner());
            let channels = self.engine.channels() as usize;
            let n = guard.len();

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
        };

        let left_spectrum_ref = self.fft_processor.process(&left_samples);
        let copy_len_l = left_spectrum_ref.len().min(self.left_spectrum.len());
        self.left_spectrum[..copy_len_l].copy_from_slice(&left_spectrum_ref[..copy_len_l]);

        let right_spectrum_ref = self.fft_processor.process(&right_samples);
        let copy_len_r = right_spectrum_ref.len().min(self.right_spectrum.len());
        self.right_spectrum[..copy_len_r].copy_from_slice(&right_spectrum_ref[..copy_len_r]);

        for i in 0..self.spectrum_copy.len() {
            self.spectrum_copy[i] = rustfft::num_complex::Complex::new(
                (self.left_spectrum[i].re + self.right_spectrum[i].re) * 0.5,
                (self.left_spectrum[i].im + self.right_spectrum[i].im) * 0.5,
            );
        }

        let bands_energy = bands::compute_band_energy(&self.spectrum_copy, &self.band_config, self.fft_processor.band_history_mut());

        let (fft_attack, fft_decay) = if let Ok(ref mut registry_opt) = self.gpu_renderer.effects.lock() {
            if let Some(ref mut registry) = **registry_opt {
                if let Ok(effect) = registry.get_or_compile_effect(registry.active, &self.gpu_renderer.device, &self.gpu_renderer.config) {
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

        let bins = self.eq_centers.process(
            &self.spectrum_copy,
            sample_rate,
            &mut self.prev_eq_bins,
            0.35,
            0.35,
            &mut self.eq_rolling_max,
            0.99,
            self.cli.gain,
            false,
            1.0,
        );

        let left_linear_bins = self.linear_centers.process(
            &self.left_spectrum,
            sample_rate,
            &mut self.prev_linear_bins_l,
            0.35,
            0.35,
            &mut self.linear_rolling_max_l,
            0.99,
            self.cli.gain,
            true,
            1.0,
            false,
            true,
        );
        let right_linear_bins = self.linear_centers.process(
            &self.right_spectrum,
            sample_rate,
            &mut self.prev_linear_bins_r,
            0.35,
            0.35,
            &mut self.linear_rolling_max_r,
            0.99,
            self.cli.gain,
            true,
            1.0,
            false,
            true,
        );

        let left_milkdrop_bins = self.linear_centers.process(
            &self.left_spectrum,
            sample_rate,
            &mut self.prev_milkdrop_bins_l,
            attack_coeff,
            decay_coeff,
            &mut self.milkdrop_rolling_max_l,
            0.99,
            self.cli.gain * 3.2,
            false,
            10.0,
            true,
            false,
        );
        let right_milkdrop_bins = self.linear_centers.process(
            &self.right_spectrum,
            sample_rate,
            &mut self.prev_milkdrop_bins_r,
            attack_coeff,
            decay_coeff,
            &mut self.milkdrop_rolling_max_r,
            0.99,
            self.cli.gain * 3.2,
            false,
            10.0,
            true,
            false,
        );

        self.milkdrop_frame_count += 1;

        let mut mono_milkdrop_bins = [0.0f32; 512];
        for i in 0..512 {
            mono_milkdrop_bins[i] = (left_milkdrop_bins[i] + right_milkdrop_bins[i]) * 0.5;
        }

        let imm_bass: f32 = mono_milkdrop_bins[0..85].iter().sum();
        let imm_mid: f32 = mono_milkdrop_bins[85..170].iter().sum();
        let imm_treble: f32 = mono_milkdrop_bins[170..256].iter().sum();

        let rate_bass = (if imm_bass > self.milkdrop_bass_avg { 0.2f32 } else { 0.5f32 }).powf(30.0 * dt);
        let rate_mid = (if imm_mid > self.milkdrop_mid_avg { 0.2f32 } else { 0.5f32 }).powf(30.0 * dt);
        let rate_treble = (if imm_treble > self.milkdrop_treble_avg { 0.2f32 } else { 0.5f32 }).powf(30.0 * dt);

        let rate_long = (if self.milkdrop_frame_count < 50 { 0.9f32 } else { 0.992f32 }).powf(30.0 * dt);

        self.milkdrop_bass_avg = self.milkdrop_bass_avg * rate_bass + imm_bass * (1.0 - rate_bass);
        self.milkdrop_mid_avg = self.milkdrop_mid_avg * rate_mid + imm_mid * (1.0 - rate_mid);
        self.milkdrop_treble_avg = self.milkdrop_treble_avg * rate_treble + imm_treble * (1.0 - rate_treble);

        self.milkdrop_bass_long_avg = self.milkdrop_bass_long_avg * rate_long + imm_bass * (1.0 - rate_long);
        self.milkdrop_mid_long_avg = self.milkdrop_mid_long_avg * rate_long + imm_mid * (1.0 - rate_long);
        self.milkdrop_treble_long_avg = self.milkdrop_treble_long_avg * rate_long + imm_treble * (1.0 - rate_long);

        let bass_rel = if self.milkdrop_bass_long_avg.abs() < 0.001 { 1.0f32 } else { imm_bass / self.milkdrop_bass_long_avg };
        let mid_rel = if self.milkdrop_mid_long_avg.abs() < 0.001 { 1.0f32 } else { imm_mid / self.milkdrop_mid_long_avg };
        let treble_rel = if self.milkdrop_treble_long_avg.abs() < 0.001 { 1.0f32 } else { imm_treble / self.milkdrop_treble_long_avg };

        let bass_att = if self.milkdrop_bass_long_avg.abs() < 0.001 { 1.0f32 } else { self.milkdrop_bass_avg / self.milkdrop_bass_long_avg };
        let mid_att = if self.milkdrop_mid_long_avg.abs() < 0.001 { 1.0f32 } else { self.milkdrop_mid_avg / self.milkdrop_mid_long_avg };
        let treble_att = if self.milkdrop_treble_long_avg.abs() < 0.001 { 1.0f32 } else { self.milkdrop_treble_avg / self.milkdrop_treble_long_avg };

        let total_energy_rel = bass_rel + mid_rel + treble_rel;
        let total_energy_att = bass_att + mid_att + treble_att;

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let secs = now.as_secs();
        let nanos = now.subsec_nanos() as f32 / 1_000_000_000.0;
        let (year, month, day) = unix_epoch_to_utc_date(secs as i64);
        let seconds_since_midnight = (secs % 86400) as f32 + nanos;
        let i_date = [
            year as f32,
            month as f32,
            day as f32,
            seconds_since_midnight,
        ];

        let is_milkdrop = if let Ok(ref mut active_effect) = self.gpu_renderer.effects.lock() {
            if let Some(ref mut registry) = **active_effect {
                if let Ok(effect) = registry.get_or_compile_effect(registry.active, &self.gpu_renderer.device, &self.gpu_renderer.config) {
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

        let is_beat = self.beat_detector.detect(&features);
        features = features.with_beat(is_beat);

        // Keep the sliding window history in fft_buf (do not clear it) so that
        // subsequent frames have a continuous stream of audio for FFT and waveforms.

        if is_beat {
            tracing::info!("Beat detected!");
        }

        Some(features)
    }

    pub fn render_frame(&mut self, features: &AudioFeatures, dt: f32) {
        let elapsed_secs = self.state.elapsed.as_secs_f32();
        if let Err(e) = self.gpu_renderer.render_frame(features, elapsed_secs, dt) {
            tracing::error!("GPU render error: {:?}", e);
        }
    }

    pub fn downsample_and_output(&mut self, _features: &AudioFeatures, hot_reload_error: Option<String>) {
        if self.transport.should_render() {
            let mut readback_encoder = self.gpu_renderer.device.create_command_encoder(
                &wgpu::CommandEncoderDescriptor {
                    label: Some("Readback Encoder"),
                },
            );

            self.gpu_renderer.begin_readback(&mut readback_encoder);
            self.gpu_renderer.queue.submit(std::iter::once(readback_encoder.finish()));
            self.gpu_renderer.map_current_write_buffer();

            match self.gpu_renderer.readback_pixels(&mut self.pixel_buffer) {
                Ok(()) => {
                    convert::pixels_to_grid(
                        &self.pixel_buffer,
                        self.gpu_renderer.config.width,
                        self.gpu_renderer.config.height,
                        &mut self.transport.grid,
                        &self.transport.capabilities,
                        &self.transport.glyph_renderer,
                    );
                    let filename = if self.state.is_loopback {
                        "Loopback Audio"
                    } else if self.state.is_demo {
                        "Demo Mode"
                    } else {
                        self.state.current_file.as_deref().unwrap_or("Demo Mode")
                    };
                    let play_state = if self.state.is_loopback { ">" } else {
                        match self.state.app_state {
                            AppState::Playing => ">",
                            AppState::Paused => "||",
                            _ => ">>",
                        }
                    };
                    let preset_cycling = match self.state.preset_repeat_mode {
                        PresetRepeatMode::Off => " R".to_string(),
                        PresetRepeatMode::Sequential => String::new(),
                        PresetRepeatMode::Shuffle => String::new(),
                    };
                    let preset_shuffle_str = if self.state.preset_shuffle { " S" } else { "" };
                    let active_preset_name = self.gpu_renderer.active_effect_name();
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
                    let preset_skipped_reason = if self.cli.dev_mode {
                        let effects = self.gpu_renderer.get_effects_clone();
                        let mut guard = effects.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(ref mut registry) = *guard {
                            registry.take_preset_skipped_reason()
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    render_info_bar(
                        &mut self.transport.grid,
                        filename,
                        play_state,
                        self.state.elapsed,
                        self.state.track_duration,
                        self.state.info_mode,
                        self.state.track_format.as_ref(),
                        self.state.track_meta.as_ref(),
                        self.state.shuffle,
                        self.state.repeat_mode,
                        self.state.preset_repeat_mode,
                        self.state.preset_shuffle,
                        &active_preset_name,
                        self.state.info_scroll,
                        &preset_section,
                        self.state.skipped_presets_count,
                        self.state.skipped_message_frames_remaining,
                        hot_reload_error.as_deref(),
                        preset_skipped_reason.as_deref(),
                        self.state.is_loopback,
                        self.state.is_demo,
                        self.state.demo_message_frames_remaining,
                    );
                    let _ = output::write_grid(
                        &self.transport.grid,
                        Some(&self.transport.previous_grid),
                        &mut self.transport.stdout,
                    );
                    std::mem::swap(&mut self.transport.grid, &mut self.transport.previous_grid);
                }
                Err(GpuError::NotReady) => {
                    // Skip
                }
                Err(e) => {
                    tracing::error!("GPU readback error: {:?}", e);
                }
            }
        }
    }

    fn run_loop(&mut self) {
        Self::trigger_prefetch_for_current(&self.gpu_renderer, &self.state, &self.shared_state);
        let mut last_frame = Instant::now();

        loop {
            let now = Instant::now();
            let delta = now.duration_since(last_frame);
            last_frame = now;

            if self.state.app_state == AppState::Playing {
                self.state.advance_time(delta);
            }

            if self.state.skipped_message_frames_remaining > 0 {
                self.state.skipped_message_frames_remaining = self.state.skipped_message_frames_remaining.saturating_sub(1);
            }

            if self.state.demo_message_frames_remaining > 0 {
                self.state.demo_message_frames_remaining = self.state.demo_message_frames_remaining.saturating_sub(1);
            }

            let hot_reload_error = self.decrement_hot_reload_timer();

            self.sync_effects_state();

            if !self.handle_inputs() {
                break;
            }

            let dt = delta.as_secs_f32();
            if self.state.is_visualizing() {
                if let Some(features) = self.process_audio_frame(dt) {
                    // Per-frame panic guard — GPU render + transport output only
                    let frame_result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                        self.render_frame(&features, dt);
                        self.downsample_and_output(&features, hot_reload_error);
                    }));
                    if let Err(panic_err) = frame_result {
                        tracing::error!("Frame processing panicked: {:?}", panic_err);
                    }
                }
            }

            let target_frame_time = std::time::Duration::from_micros(1_000_000 / self.cli.refresh_rate as u64);
            let elapsed = now.elapsed();
            if elapsed < target_frame_time {
                std::thread::sleep(target_frame_time - elapsed);
            }
        }
    }

    pub fn run(&mut self) {
        self.run_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::unix_epoch_to_utc_date;

    #[test]
    fn test_unix_epoch_to_utc_date_epoch() {
        assert_eq!(unix_epoch_to_utc_date(0), (1970, 1, 1));
    }

    #[test]
    fn test_unix_epoch_to_utc_date_known_dates() {
        assert_eq!(unix_epoch_to_utc_date(946_684_800), (2000, 1, 1));
        assert_eq!(unix_epoch_to_utc_date(1_709_205_296), (2024, 2, 29));
        assert_eq!(unix_epoch_to_utc_date(1_780_434_600), (2026, 6, 2));
    }

    #[test]
    fn test_unix_epoch_to_utc_date_rollover_boundaries() {
        assert_eq!(unix_epoch_to_utc_date(1_709_164_799), (2024, 2, 28));
        assert_eq!(unix_epoch_to_utc_date(1_709_164_800), (2024, 2, 29));
        assert_eq!(unix_epoch_to_utc_date(1_709_251_199), (2024, 2, 29));
        assert_eq!(unix_epoch_to_utc_date(1_709_251_200), (2024, 3, 1));
        assert_eq!(unix_epoch_to_utc_date(1_735_689_599), (2024, 12, 31));
        assert_eq!(unix_epoch_to_utc_date(1_735_689_600), (2025, 1, 1));
    }
}
