use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::audio::{duration_from_format, parse_m3u, scan_audio_files};
use crate::config::Cli;
use crate::controls::TerminalGuard;
use crate::controls::input::{KeyEvent, KeyboardInput};
use crate::audio::AudioEngine;
use crate::engine::frame::{FrameContext, process_frame};
use crate::engine::state::{AppState, EngineState, PresetRepeatMode};
use crate::fft::bands;
use crate::fft::eq_bins::{EqBinCenters, FFT_SIZE, LinearBinCenters, NUM_EQ_BINS};
use crate::fft::features::BeatDetector;
use crate::fft::processor::FFTProcessor;
use crate::renderer::{GpuRenderer, RenderConfig, TransitionSpeed};
use crate::shaders::HotReloadHandler;
use crate::shaders::ShaderFormat;
use crate::shaders::hot_reload::watch_shader_directory;
use crate::shaders::loader::discover_shaders_with_check;
use crate::shaders::{clear_error_log, log_shader_error};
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
    pub(crate) cli: Cli,
    pub(crate) keyboard: KeyboardInput,
    _guard: TerminalGuard,
    pub(crate) audio: AudioEngine,
    pub(crate) state: EngineState,
    pub(crate) fft_processor: FFTProcessor,
    pub(crate) spectrum_copy: Vec<rustfft::num_complex::Complex<f32>>,
    pub(crate) left_spectrum: Vec<rustfft::num_complex::Complex<f32>>,
    pub(crate) right_spectrum: Vec<rustfft::num_complex::Complex<f32>>,
    pub(crate) current_sample_rate: f32,
    pub(crate) band_config: crate::fft::bands::BandConfig,
    pub(crate) beat_detector: BeatDetector,
    pub(crate) eq_centers: EqBinCenters,
    pub(crate) linear_centers: LinearBinCenters,
    pub(crate) prev_eq_bins: [f32; NUM_EQ_BINS],
    pub(crate) eq_rolling_max: f32,
    pub(crate) prev_linear_bins_l: [f32; NUM_EQ_BINS],
    pub(crate) prev_linear_bins_r: [f32; NUM_EQ_BINS],
    pub(crate) linear_rolling_max_l: f32,
    pub(crate) linear_rolling_max_r: f32,
    pub(crate) prev_milkdrop_bins_l: [f32; NUM_EQ_BINS],
    pub(crate) prev_milkdrop_bins_r: [f32; NUM_EQ_BINS],
    pub(crate) milkdrop_rolling_max_l: f32,
    pub(crate) milkdrop_rolling_max_r: f32,
    pub(crate) milkdrop_bass_avg: f32,
    pub(crate) milkdrop_mid_avg: f32,
    pub(crate) milkdrop_treble_avg: f32,
    pub(crate) milkdrop_bass_long_avg: f32,
    pub(crate) milkdrop_mid_long_avg: f32,
    pub(crate) milkdrop_treble_long_avg: f32,
    pub(crate) milkdrop_frame_count: usize,
    pub(crate) render_config: Arc<Mutex<RenderConfig>>,
    pub(crate) gpu_renderer: GpuRenderer,
    pub(crate) transport: Transport,
    pub(crate) pixel_buffer: Vec<u8>,
    pub(crate) shared_state: Arc<Mutex<EngineState>>,
    _watcher: Option<notify::RecommendedWatcher>,
    pub(crate) is_milkdrop: bool,
}

impl VisualizerApp {
    pub fn new(cli: Cli) -> Result<Self, Box<dyn std::error::Error>> {
        // Setup terminal with RAII guard — cleanup always runs on Drop
        let keyboard = KeyboardInput::new();
        let guard = TerminalGuard::new()?;

        // Initialize engine
        let mut audio = AudioEngine::new();
        let mut state = EngineState::new();

        // Preset auto-advance interval (PRES-01)
        let preset_interval = Duration::from_secs(cli.preset_interval);
        state.preset_interval = preset_interval;

        // Load from --media flag, start loopback by default, or fall back to demo mode
        if let Some(ref path) = cli.media {
            let path = std::fs::canonicalize(path)
                .map_err(|e| format!("Failed to resolve path '{}': {}", path.display(), e))?;

            if !path.exists() {
                return Err(format!("Specified path does not exist: {}", path.display()).into());
            }

            if path.is_dir() {
                let files = scan_audio_files(&path, true);
                if files.is_empty() {
                    return Err(format!(
                        "No supported audio files found in folder: {}",
                        path.display()
                    )
                    .into());
                }
                state.set_playlist(files);
                let first = state.playlist[0].clone();
                state.current_file = Some(first.clone());
                let format = audio.load(&first)?;
                state.track_duration = duration_from_format(&format);
                state.track_format = Some(format);
                state.track_meta = audio.get_track_meta();
                state.transition(AppState::Playing);
                audio.play()?;
            } else {
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default();

                if ext == "m3u" || ext == "m3u8" {
                    let files = parse_m3u(&path);
                    if files.is_empty() {
                        return Err(format!(
                            "No valid audio files found in playlist: {}",
                            path.display()
                        )
                        .into());
                    }
                    state.set_playlist(files);
                    let first = state.playlist[0].clone();
                    state.current_file = Some(first.clone());
                    let format = audio.load(&first)?;
                    state.track_duration = duration_from_format(&format);
                    state.track_format = Some(format);
                    state.track_meta = audio.get_track_meta();
                    state.transition(AppState::Playing);
                    audio.play()?;
                } else {
                    let file_path = path.to_string_lossy().to_string();
                    state.set_playlist(vec![file_path.clone()]);
                    state.current_file = Some(file_path.clone());
                    let format = audio.load(&file_path)?;
                    state.track_duration = duration_from_format(&format);
                    state.track_format = Some(format);
                    state.track_meta = audio.get_track_meta();
                    state.transition(AppState::Playing);
                    audio.play()?;
                }
            }
        } else {
            // Default: loopback capture
            if let Err(e) = audio.start_loopback() {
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
        let current_sample_rate = audio.sample_rate() as f32;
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
        let startup_config = render_config
            .lock()
            .expect("failed to lock render_config")
            .clone();
        let mut gpu_renderer = pollster::block_on(GpuRenderer::new(&startup_config))?;

        // Initialize terminal transport
        let transport = Transport::new(&startup_config);
        tracing::info!(
            "Terminal: {}",
            crate::transport::capabilities_string(transport.capabilities())
        );

        let pixel_buffer =
            vec![0u8; (gpu_renderer.config.width * gpu_renderer.config.height * 4) as usize];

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
                if let Some(json_name) = crate::shaders::loader::try_extract_json_name(&preset_path)
                {
                    name = json_name;
                }

                if format == ShaderFormat::Incompatible {
                    if let Some(d) = diag {
                        tracing::warn!(
                            "Skipping {}: {}",
                            preset_path.display(),
                            d.human_readable()
                        );
                        skipped_presets.push((name, d.human_readable()));
                    } else {
                        tracing::warn!("Skipping {}: incompatible shader", preset_path.display());
                        skipped_presets.push((name, "incompatible shader".to_string()));
                    }
                } else if let Some(r) = gpu_renderer
                    .effects
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_mut()
                {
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
                let mut name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("unknown")
                    .to_string();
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
                if let Some(r) = gpu_renderer
                    .effects
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_mut()
                {
                    r.register_external(name, path.clone(), format.clone(), diagnostic.clone());
                }
            }
        }

        // Write error log entries
        let _ = clear_error_log();
        state.skipped_presets_count = skipped_presets.len() as u32;
        state.skipped_message_frames_remaining = 60;
        for (name, reason) in &skipped_presets {
            log_shader_error(name, reason);
        }
        if !skipped_presets.is_empty() {
            tracing::info!(
                "{} preset(s) skipped due to incompatibility",
                skipped_presets.len()
            );
        }

        let shared_state = Arc::new(Mutex::new(EngineState::new()));
        gpu_renderer.set_engine_state(Arc::clone(&shared_state));

        // Start watcher
        let watcher = if preset_path.is_dir() || preset_path.is_file() {
            let (watch_dir, watch_file) = if preset_path.is_file() {
                (
                    preset_path
                        .parent()
                        .unwrap_or(std::path::Path::new("."))
                        .to_path_buf(),
                    Some(preset_path.clone()),
                )
            } else {
                (preset_path.clone(), None)
            };

            let handler = HotReloadHandler::new(
                Arc::clone(&gpu_renderer.device),
                Arc::clone(&render_config),
                gpu_renderer.get_effects_clone(),
                Arc::clone(&shared_state),
                |name, reason| {
                    log_shader_error(name, reason);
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
            tracing::info!(
                "Preset auto-advance interval: {}s",
                preset_interval.as_secs()
            );
        } else {
            tracing::info!("Preset auto-advance disabled (--preset-interval 0)");
        }

        Ok(Self {
            cli,
            keyboard,
            _guard: guard,
            audio,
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
            is_milkdrop: false,
        })
    }

    fn run_loop(&mut self) {
        VisualizerApp::trigger_prefetch_for_current(
            &self.gpu_renderer,
            &self.state,
            &self.shared_state,
        );
        let mut last_frame = Instant::now();

        loop {
            let now = Instant::now();
            let delta = now.duration_since(last_frame);
            last_frame = now;

            if !process_frame(FrameContext { app: self, delta }) {
                break;
            }

            let target_frame_time = Duration::from_micros(1_000_000 / self.cli.refresh_rate as u64);
            let elapsed = now.elapsed();
            if elapsed < target_frame_time {
                std::thread::sleep(target_frame_time - elapsed);
            }
        }
    }

    pub fn handle_inputs(&mut self) -> bool {
        let key_event = self.keyboard.poll();

        if let Some((cols, rows)) = self.keyboard.last_resize.take() {
            let new_cols = cols as u32;
            let new_rows = rows as u32;
            let (last_term_cols, last_term_rows) = {
                let cfg = self
                    .render_config
                    .lock()
                    .expect("failed to lock render_config")
                    .clone();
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
                    cfg.height =
                        ((resize_h as f32 * scale as f32) / cell_aspect_ratio).round() as u32;
                }
                self.pixel_buffer.resize(
                    (self.gpu_renderer.config.width * self.gpu_renderer.config.height * 4) as usize,
                    0,
                );
            }
        }

        if let Some(key_event) = key_event {
            match key_event {
                KeyEvent::PlayPause => {
                    if self.state.is_loopback {
                        // No-Op
                    } else if self.state.app_state == AppState::Playing {
                        self.audio.pause();
                        self.state.transition(AppState::Paused);
                    } else if self.state.app_state == AppState::Paused {
                        if self.audio.track_ended() {
                            let _ = self.audio.seek(Duration::ZERO);
                            self.state.elapsed = Duration::ZERO;
                        }
                        if let Err(e) = self.audio.play() {
                            tracing::error!("Failed to resume playback: {}", e);
                        }
                        self.state.transition(AppState::Playing);
                    } else if self.state.app_state == AppState::Loading {
                        self.state.transition(AppState::Playing);
                    }
                }
                KeyEvent::Stop => {
                    if self.state.is_loopback {
                        self.audio.stop();
                        self.state.is_loopback = false;
                        self.state.is_demo = true;
                        self.state.demo_message_frames_remaining = 60;
                        tracing::info!("Loopback stopped — switching to demo mode");
                    } else {
                        self.audio.stop();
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
                        match self.audio.seek(new_pos) {
                            Err(e) => {
                                tracing::error!("Seek forward failed: {}", e);
                            }
                            Ok(actual_pos) => {
                                self.state.elapsed = actual_pos;
                                tracing::info!(
                                    "Seek forward {}s → position: {:?}",
                                    seek_delta.as_secs(),
                                    actual_pos
                                );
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
                        match self.audio.seek(new_pos) {
                            Err(e) => {
                                tracing::error!("Seek backward failed: {}", e);
                            }
                            Ok(actual_pos) => {
                                self.state.elapsed = actual_pos;
                                tracing::info!(
                                    "Seek backward {}s → position: {:?}",
                                    seek_delta.as_secs(),
                                    actual_pos
                                );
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
                            self.audio.stop();
                            self.state.current_file = Some(next_path.clone());
                            match self.audio.load(&next_path) {
                                Ok(format) => {
                                    self.state.track_duration = duration_from_format(&format);
                                    self.state.track_format = Some(format);
                                    self.state.track_meta = self.audio.get_track_meta();
                                    self.state.info_scroll = 0;
                                    self.state.transition(AppState::Playing);
                                    if let Err(e) = self.audio.play() {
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
                            self.audio.stop();
                            self.state.current_file = Some(track_path.clone());
                            match self.audio.load(&track_path) {
                                Ok(format) => {
                                    self.state.track_duration = duration_from_format(&format);
                                    self.state.track_format = Some(format);
                                    self.state.track_meta = self.audio.get_track_meta();
                                    self.state.info_scroll = 0;
                                    self.state.transition(AppState::Playing);
                                    if let Err(e) = self.audio.play() {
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
                    let transition_ms = self
                        .gpu_renderer
                        .config
                        .transition_speed
                        .transition_duration_ms();
                    self.gpu_renderer.handle_preset_switch(
                        old_index,
                        self.state.current_preset,
                        transition_ms / 1000.0,
                    );
                    Self::trigger_prefetch_for_current(
                        &self.gpu_renderer,
                        &self.state,
                        &self.shared_state,
                    );
                }
                KeyEvent::PresetNext => {
                    let old_index = self.gpu_renderer.active_effect_index();
                    self.state.cycle_preset_with_shuffle();
                    self.gpu_renderer.activate_effect(self.state.current_preset);
                    let transition_ms = self
                        .gpu_renderer
                        .config
                        .transition_speed
                        .transition_duration_ms();
                    self.gpu_renderer.handle_preset_switch(
                        old_index,
                        self.state.current_preset,
                        transition_ms / 1000.0,
                    );
                    Self::trigger_prefetch_for_current(
                        &self.gpu_renderer,
                        &self.state,
                        &self.shared_state,
                    );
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
            let transition_ms = self
                .gpu_renderer
                .config
                .transition_speed
                .transition_duration_ms();
            self.gpu_renderer.handle_preset_switch(
                old_index,
                self.state.current_preset,
                transition_ms / 1000.0,
            );
            tracing::info!(
                "Auto-advanced to preset {} ({})",
                self.state.current_preset,
                self.gpu_renderer.active_effect_name()
            );
            Self::trigger_prefetch_for_current(&self.gpu_renderer, &self.state, &self.shared_state);
        }

        // Auto-advance track
        if self.state.has_playlist() && self.audio.track_ended() {
            tracing::info!("Track ended — advancing to next track");
            if let Some(next_path) = self.state.next_track() {
                self.audio.stop();
                self.state.current_file = Some(next_path.clone());
                match self.audio.load(&next_path) {
                    Ok(format) => {
                        self.state.track_duration = duration_from_format(&format);
                        self.state.track_format = Some(format);
                        self.state.track_meta = self.audio.get_track_meta();
                        self.state.info_scroll = 0;
                        self.state.transition(AppState::Playing);
                        if let Err(e) = self.audio.play() {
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
                self.audio.stop();
                self.state.transition(AppState::Paused);
            }
        }

        true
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
