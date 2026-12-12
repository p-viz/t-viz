use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::audio::AudioEngine;
use crate::audio::{duration_from_format, parse_m3u, scan_audio_files};
use crate::config::Cli;
use crate::controls::TerminalGuard;
use crate::controls::input::{KeyEvent, KeyboardInput};
use crate::engine::audio_analysis::AudioAnalysisState;
use crate::engine::beat_cuts::{BeatCutController, BeatCutMode};
use crate::engine::frame::{FrameContext, process_frame};
use crate::engine::state::{AppState, EngineState, PresetRepeatMode, TransientState};
use crate::renderer::{GpuRenderer, RenderConfig, TransitionSpeed};
use crate::shaders::HotReloadHandler;
use crate::shaders::ShaderFormat;
use crate::shaders::error_log::ShaderErrorContext;
use crate::shaders::hot_reload::watch_shader_directory;
use crate::shaders::loader::discover_shaders_with_check;
use crate::shaders::{clear_error_log, log_shader_error_with};
use crate::transport::Transport;
use crate::vis::effect_trait::VisualEffect;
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

/// Load and play a track, updating playlist state and audio engine.
/// Returns Ok(()) on success, Err on load failure.
fn load_and_play_track(
    state: &mut EngineState,
    audio: &mut AudioEngine,
    path: &str,
    reset_scroll: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    state.playlist.current_file = Some(path.to_string());
    let format = audio.load(path)?;
    state.playlist.track_duration = duration_from_format(&format);
    state.playlist.track_format = Some(format);
    state.playlist.track_meta = audio.get_track_meta();
    if reset_scroll {
        state.ui.info_scroll = 0;
    }
    state.transition(AppState::Playing);
    if let Err(e) = audio.play() {
        tracing::error!("Failed to play: {}", e);
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct PendingPresetSwitch {
    target: usize,
    transition_ms: f32,
    mode: u32,
}

/// Info-bar demo-fallback banner when system audio loopback cannot start.
fn loopback_fallback_banner(err: &crate::audio::PlayerError) -> &'static str {
    match err {
        crate::audio::PlayerError::LoopbackUnsupportedWsl => {
            "Loopback not supported on WSL — use --media or --mic (demo mode)"
        }
        _ => "Loopback unavailable — no system audio detected, running in demo mode",
    }
}

/// Info-bar demo-fallback banner when microphone capture cannot start.
fn mic_fallback_banner(err: &crate::audio::PlayerError) -> &'static str {
    match err {
        crate::audio::PlayerError::NoInputDevice => {
            "No microphone / audio input device detected — running in demo mode"
        }
        _ => "Mic unavailable — check input device or permissions (demo mode)",
    }
}

/// Deferred audio source held back while `--retro` plays the Fairlight startup
/// intro sound + decrunch greets, then started right as the first preset kicks in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingRetroAudio {
    Playlist,
    Mic,
    Loopback,
}

pub struct VisualizerApp {
    pub(crate) cli: Cli,
    pub(crate) keyboard: KeyboardInput,
    _guard: TerminalGuard,
    pub(crate) audio: AudioEngine,
    pub(crate) state: EngineState,
    pub(crate) audio_analysis: AudioAnalysisState,
    pub(crate) render_config: Arc<Mutex<RenderConfig>>,
    pub(crate) gpu_renderer: GpuRenderer,
    pub(crate) transport: Transport,
    pub(crate) pixel_buffer: Vec<u8>,
    pub(crate) transient_state: Arc<Mutex<TransientState>>,
    _watcher: Option<notify::RecommendedWatcher>,
    _watcher_thread: Option<std::thread::JoinHandle<()>>,
    pub(crate) shader_time: f32,
    pending_preset: Option<PendingPresetSwitch>,
    pending_retro_audio: Option<PendingRetroAudio>,
}

impl Drop for VisualizerApp {
    fn drop(&mut self) {
        // Drop the file watcher first. This closes the notify event channel,
        // signaling the watcher thread to exit.
        drop(self._watcher.take());

        // Join the watcher thread to ensure it has fully exited and released
        // its Arc<Device> clone before GPU resources are torn down. On
        // Linux/Vulkan the Device must outlive the Instance — without this
        // join the watcher thread can still hold the last Device reference
        // when GpuRenderer drops its Instance, causing use-after-free.
        if let Some(handle) = self._watcher_thread.take() {
            let _ = handle.join();
        }
    }
}

impl VisualizerApp {
    fn random_transition_mode() -> u32 {
        rand::random::<u32>() % 8
    }

    pub fn new(cli: Cli) -> Result<Self, Box<dyn std::error::Error>> {
        // Setup terminal with RAII guard — cleanup always runs on Drop
        let keyboard = KeyboardInput::new();
        let guard = TerminalGuard::new()?;

        // Initialize engine
        let mut audio = AudioEngine::new();
        let mut state = EngineState::new();

        // Preset auto-advance interval (PRES-01) — production floor 5s (0=off, 1=smoke)
        let clamped = crate::config::cli::clamp_preset_interval(cli.preset_interval);
        let preset_interval = Duration::from_secs(clamped);
        state.preset.preset_interval = preset_interval;

        // Load from --media flag, start mic input, start loopback by default, or fall back to demo mode.
        // In `--retro` mode we validate/queue the source up front so bad paths fail fast,
        // then defer starting it until the Fairlight intro sound + decrunch finishes.
        let mut pending_retro_audio: Option<PendingRetroAudio> = None;
        if let Some(ref path) = cli.media {
            if cli.mic.is_on() {
                tracing::warn!("--mic ignored: --media takes precedence");
            }
            let path = std::fs::canonicalize(path)
                .map_err(|e| format!("Failed to resolve path '{}': {}", path, e))?;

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
                if cli.retro {
                    pending_retro_audio = Some(PendingRetroAudio::Playlist);
                } else {
                    let first = state.playlist.playlist[0].clone();
                    load_and_play_track(&mut state, &mut audio, &first, false)?;
                }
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
                    if cli.retro {
                        pending_retro_audio = Some(PendingRetroAudio::Playlist);
                    } else {
                        let first = state.playlist.playlist[0].clone();
                        load_and_play_track(&mut state, &mut audio, &first, false)?;
                    }
                } else {
                    let file_path = path.to_string_lossy().to_string();
                    state.set_playlist(vec![file_path.clone()]);
                    if cli.retro {
                        pending_retro_audio = Some(PendingRetroAudio::Playlist);
                    } else {
                        load_and_play_track(&mut state, &mut audio, &file_path, false)?;
                    }
                }
            }
        } else if cli.mic.is_on() {
            if cli.retro {
                pending_retro_audio = Some(PendingRetroAudio::Mic);
            } else if let Err(e) = audio.start_mic_input() {
                tracing::error!("Failed to start mic input: {}", e);
                state.transition(AppState::Playing);
                state.core.is_mic = false;
                state.core.is_demo = true;
                state.ui.demo_message_frames_remaining = 180;
                state.ui.demo_message_text = Some(mic_fallback_banner(&e));
                tracing::info!("Mic unavailable — running in demo mode");
            } else {
                state.transition(AppState::Playing);
                state.core.is_mic = true;
                tracing::info!("Mic input started");
            }
        } else if cli.retro {
            pending_retro_audio = Some(PendingRetroAudio::Loopback);
        } else {
            // Default: loopback capture
            if let Err(e) = audio.start_loopback() {
                tracing::error!("Failed to start loopback: {}", e);
                state.transition(AppState::Playing);
                state.core.is_loopback = false;
                state.core.is_demo = true;
                state.ui.demo_message_frames_remaining = 180;
                state.ui.demo_message_text = Some(loopback_fallback_banner(&e));
                tracing::info!("Loopback unavailable — running in demo mode");
            } else {
                state.transition(AppState::Playing);
                state.core.is_loopback = true;
                tracing::info!("Loopback capture started");
            }
        }

        // Initialize audio analysis state
        let audio_analysis = AudioAnalysisState::new(audio.sample_rate() as f32);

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
            "random" => TransitionSpeed::Random,
            custom => {
                if let Ok(ms) = custom.parse::<f32>() {
                    TransitionSpeed::Custom(ms.clamp(50.0, 5000.0))
                } else {
                    tracing::warn!("Invalid transition-speed '{}', using random", custom);
                    TransitionSpeed::Random
                }
            }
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
            enable_profiling: cli.dev_mode.is_on(),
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
        if cli.builtins.is_on() {
            registry.register_builtin("Equaliser Bars", PresetSource::BuiltInEqualiser);
            registry.register_builtin("Spectrogram", PresetSource::BuiltInSpectrogram);
            registry.register_builtin("Oscilloscope", PresetSource::BuiltInOscilloscope);
        }
        // decrunching is NOT registered as a preset — it's infrastructure for beat cuts only
        registry.set_dev_mode(cli.dev_mode.is_on());
        gpu_renderer.set_effect_registry(registry);

        // Load external presets
        let mut skipped_presets: Vec<(String, String)> = Vec::new();
        let preset_path = PathBuf::from(&cli.preset);
        if preset_path.is_file() {
            let extension = preset_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");

            if extension == "zip" {
                match crate::shaders::zip_loader::read_shader_from_zip(&preset_path) {
                    Ok((_entry_name, content, format)) => {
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
                        if let Some(json_name) =
                            crate::shaders::loader::try_extract_json_name(&preset_path)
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
                                tracing::warn!(
                                    "Skipping {}: incompatible shader",
                                    preset_path.display()
                                );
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
                    }
                    Err(e) => {
                        tracing::warn!(
                            "Failed to read zip preset {}: {}",
                            preset_path.display(),
                            e
                        );
                    }
                }
            } else if let Ok(bytes) = std::fs::read(&preset_path) {
                let content = String::from_utf8_lossy(&bytes);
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
        state.preset.skipped_presets_count = skipped_presets.len() as u32;
        state.preset.skipped_message_frames_remaining = 60;
        for (name, reason) in &skipped_presets {
            let ctx = ShaderErrorContext::stage(crate::shaders::error_log::ShaderStage::Read);
            log_shader_error_with(name, reason, Some(&ctx));
        }
        if !skipped_presets.is_empty() {
            tracing::info!(
                "{} preset(s) skipped due to incompatibility",
                skipped_presets.len()
            );
        }

        let transient_state = Arc::new(Mutex::new(TransientState::default()));
        gpu_renderer.set_transient_state(Arc::clone(&transient_state));

        // Start watcher
        let (watcher, watcher_thread) = if preset_path.is_dir() || preset_path.is_file() {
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
                Arc::clone(&transient_state),
                |name, reason| {
                    let ctx =
                        ShaderErrorContext::stage(crate::shaders::error_log::ShaderStage::Pipeline);
                    log_shader_error_with(name, reason, Some(&ctx));
                },
                watch_file,
            );

            match watch_shader_directory(&watch_dir, handler) {
                Ok((w, handle)) => (Some(w), Some(handle)),
                Err(e) => {
                    tracing::warn!("Failed to start preset watcher: {}", e);
                    (None, None)
                }
            }
        } else {
            (None, None)
        };

        state.preset.total_presets = gpu_renderer.effect_count();

        // Initialize beat cut controller (glitch cuts are exclusive to --retro)
        let beat_cut_mode = if cli.retro {
            BeatCutMode::GlitchCut
        } else if cli.hard_cuts.is_on() {
            BeatCutMode::HardCut
        } else {
            BeatCutMode::Off
        };
        state.beat_cuts = BeatCutController::new(beat_cut_mode);

        if cli.retro {
            state.ui.retro_mode = true;
            state.ui.retro_intro_remaining = crate::transport::retro_bar::RETRO_INTRO_GLITCH_SECS;
            state.transition(AppState::Playing);
            tracing::info!("Retro demoscene mode active");
        }

        // Initialize glitch effect if needed
        if beat_cut_mode == BeatCutMode::GlitchCut {
            let mut glitch_effect = crate::vis::glitch::GlitchCutEffect::new();
            glitch_effect.init(&gpu_renderer.device, &gpu_renderer.config);
            gpu_renderer.set_glitch_cut_effect(Box::new(glitch_effect));
        }

        // Start the embedded Fairlight intro MOD right after GPU/preset init so audio
        // and the startup decrunch greets begin in lock-step at t=0.
        if cli.retro {
            match audio.load_tracker_bytes(
                crate::transport::retro_bar::FAIRLIGHT_INTRO_MOD,
                Some("mod"),
                "fairlight.mod",
            ) {
                Ok(fmt) => {
                    if let Some(dur) = duration_from_format(&fmt) {
                        let secs = dur.as_secs_f32();
                        if secs > 0.5 {
                            state.ui.retro_intro_remaining = secs;
                        }
                    }
                    if let Err(e) = audio.play() {
                        tracing::warn!(
                            "Failed to play Fairlight intro audio (running silent intro): {}",
                            e
                        );
                    }
                }
                Err(e) => {
                    tracing::warn!("Failed to load Fairlight intro MOD: {}", e);
                }
            }
        }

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
            audio_analysis,
            render_config,
            gpu_renderer,
            transport,
            pixel_buffer,
            transient_state,
            _watcher: watcher,
            _watcher_thread: watcher_thread,
            shader_time: 0.0,
            pending_preset: None,
            pending_retro_audio,
        })
    }

    /// Activate an effect and cache its metadata to avoid per-frame Mutex locks.
    fn activate_and_cache_effect(&mut self, index: usize) {
        self.gpu_renderer.activate_effect(index);
        if let Ok(mut registry_opt) = self.gpu_renderer.effects.lock()
            && let Some(ref mut registry) = *registry_opt
            && let Ok(effect) = registry.get_or_compile_effect(
                registry.active,
                &self.gpu_renderer.device,
                &self.gpu_renderer.config,
            )
        {
            self.audio_analysis.is_milkdrop = effect.is_milkdrop();
            let (a, d) = effect.get_fft_attack_decay();
            self.audio_analysis.fft_attack = a;
            self.audio_analysis.fft_decay = d;
            self.gpu_renderer.cached_effect_name = registry.active_name().to_string();
            self.gpu_renderer.cached_shader_type = registry.active_shader_type().to_string();
        }
    }

    fn is_preset_cached(&self, idx: usize) -> bool {
        self.gpu_renderer.is_effect_cached(idx)
    }

    fn trigger_prefetch_index(&self, idx: usize) {
        let effects_clone = self.gpu_renderer.get_effects_clone();
        let device_clone = Arc::clone(&self.gpu_renderer.device);
        let config_clone = self.gpu_renderer.config.clone();
        EffectRegistry::trigger_prefetch(
            effects_clone,
            idx,
            device_clone,
            config_clone,
            Some(Arc::clone(&self.transient_state)),
        );
    }

    fn poll_pending_preset(&mut self) -> bool {
        // Poll GpuRenderer's deferred transition (file presets) first.
        if self.gpu_renderer.poll_pending_transition() {
            // GpuRenderer promoted its pending crossfade; sync state to the new preset.
            if let Some(t) = self.gpu_renderer.transition.as_ref() {
                self.state.preset.current_preset =
                    t.new_effect_index % self.state.preset.total_presets.max(1);
                self.state.preset.last_preset_advance = Instant::now();
                // Sync audio/preset metadata like activate_and_cache_effect but for the new index.
                self.activate_and_cache_effect(self.state.preset.current_preset);
                Self::trigger_prefetch_for_current(
                    &self.gpu_renderer,
                    &self.state,
                    &self.transient_state,
                );
            }
            return true;
        }
        let Some(pending) = self.pending_preset.clone() else {
            return false;
        };
        let (cached, in_flight) = {
            let guard = self
                .gpu_renderer
                .effects
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(ref reg) = *guard {
                (
                    reg.is_ready_for_switch(pending.target),
                    reg.is_in_flight(pending.target),
                )
            } else {
                (false, false)
            }
        };
        if !cached {
            if !in_flight {
                tracing::warn!(
                    "Deferred preset {} aborted (compile failed in background); skipping to next preset",
                    pending.target
                );
                self.pending_preset = None;
                self.state.cycle_preset_with_shuffle();
                self.state.preset.last_preset_advance = Instant::now();
            }
            return false;
        }
        let old = self.gpu_renderer.active_effect_index();
        // Commit the deferred preset cycle.
        self.state.preset.current_preset = pending.target;
        self.state.preset.last_preset_advance = Instant::now();
        self.activate_and_cache_effect(pending.target);
        self.gpu_renderer.handle_preset_switch(
            old,
            pending.target,
            pending.transition_ms / 1000.0,
            pending.mode,
        );
        Self::trigger_prefetch_for_current(&self.gpu_renderer, &self.state, &self.transient_state);
        tracing::info!("Promoted deferred preset {} -> {}", old, pending.target);
        self.pending_preset = None;
        true
    }

    fn run_loop(&mut self) {
        VisualizerApp::trigger_prefetch_for_current(
            &self.gpu_renderer,
            &self.state,
            &self.transient_state,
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

    /// Kick off the deferred media / mic / loopback audio source once the
    /// `--retro` Fairlight intro completes.
    fn finish_retro_intro_audio(&mut self) {
        let Some(pending) = self.pending_retro_audio.take() else {
            return;
        };
        self.audio.stop();
        self.audio.fft_consumer_drain();
        self.audio_analysis.left_history.fill(0.0);
        self.audio_analysis.right_history.fill(0.0);
        self.state.core.elapsed = Duration::ZERO;
        self.state.preset.last_preset_advance = Instant::now();

        match pending {
            PendingRetroAudio::Playlist => {
                if let Some(first) = self.state.playlist.playlist.first().cloned()
                    && let Err(e) =
                        load_and_play_track(&mut self.state, &mut self.audio, &first, true)
                {
                    tracing::error!("Failed to start deferred media after retro intro: {}", e);
                    self.state.transition(AppState::Paused);
                }
            }
            PendingRetroAudio::Mic => {
                if let Err(e) = self.audio.start_mic_input() {
                    tracing::error!("Failed to start mic input: {}", e);
                    self.state.transition(AppState::Playing);
                    self.state.core.is_mic = false;
                    self.state.core.is_demo = true;
                    self.state.ui.demo_message_frames_remaining = 180;
                    self.state.ui.demo_message_text = Some(mic_fallback_banner(&e));
                    tracing::info!("Mic unavailable — running in demo mode");
                } else {
                    self.state.transition(AppState::Playing);
                    self.state.core.is_mic = true;
                    tracing::info!("Mic input started");
                }
            }
            PendingRetroAudio::Loopback => {
                if let Err(e) = self.audio.start_loopback() {
                    tracing::error!("Failed to start loopback: {}", e);
                    self.state.transition(AppState::Playing);
                    self.state.core.is_loopback = false;
                    self.state.core.is_demo = true;
                    self.state.ui.demo_message_frames_remaining = 180;
                    self.state.ui.demo_message_text = Some(loopback_fallback_banner(&e));
                    tracing::info!("Loopback unavailable — running in demo mode");
                } else {
                    self.state.transition(AppState::Playing);
                    self.state.core.is_loopback = true;
                    tracing::info!("Loopback capture started");
                }
            }
        }
    }

    pub fn handle_inputs(&mut self, dt: f32) -> bool {
        // When the --retro startup intro finishes, kick in the user's audio & first preset.
        if self.state.ui.retro_intro_remaining <= 0.0 && self.pending_retro_audio.is_some() {
            self.finish_retro_intro_audio();
        }
        let in_retro_intro = self.state.ui.retro_intro_remaining > 0.0;

        // Promote any deferred preset switch whose background compile finished.
        self.poll_pending_preset();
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
                    if in_retro_intro || self.state.core.is_loopback || self.state.core.is_mic {
                        // No-Op
                    } else if self.state.core.app_state == AppState::Playing {
                        self.audio.pause();
                        self.state.transition(AppState::Paused);
                    } else if self.state.core.app_state == AppState::Paused {
                        if self.audio.track_ended() {
                            let _ = self.audio.seek(Duration::ZERO);
                            self.state.core.elapsed = Duration::ZERO;
                        }
                        if let Err(e) = self.audio.play() {
                            tracing::error!("Failed to resume playback: {}", e);
                        }
                        self.state.transition(AppState::Playing);
                    } else if self.state.core.app_state == AppState::Loading {
                        self.state.transition(AppState::Playing);
                    }
                }
                KeyEvent::ToggleMute => {
                    let (muted, vol) = self.audio.toggle_mute();
                    self.state.ui.volume_hud_remaining = 1.5;
                    self.state.ui.sensitivity_hud_remaining = 0.0;
                    tracing::info!(
                        "Audio {}: {:.0}%",
                        if muted { "muted" } else { "unmuted" },
                        vol * 100.0
                    );
                }
                KeyEvent::ToggleHelp => {
                    self.state.ui.toggle_help();
                }
                KeyEvent::Dismiss => {
                    self.state.ui.show_help = false;
                }
                KeyEvent::CycleSensitivity => {
                    let (next_val, label) = next_sensitivity_preset(self.cli.sensitivity);
                    self.cli.sensitivity = next_val;
                    self.state.ui.sensitivity_hud_label =
                        format!("FFT Sensitivity: {label} ({next_val:.1}x)");
                    self.state.ui.sensitivity_hud_remaining = 1.5;
                    self.state.ui.volume_hud_remaining = 0.0;
                    tracing::info!("FFT sensitivity set to {} ({:.1}x)", label, next_val);
                }
                KeyEvent::Quit => {
                    self.state.transition(AppState::Quitting);
                    return false;
                }
                KeyEvent::SeekForward => {
                    if in_retro_intro || self.state.core.is_loopback || self.state.core.is_mic {
                        // No-Op
                    } else {
                        let seek_delta = Duration::from_secs(5);
                        let new_pos = self.state.core.elapsed.saturating_add(seek_delta);
                        match self.audio.seek(new_pos) {
                            Err(crate::audio::seek::SeekError::UnsupportedSeek) => {
                                tracing::debug!(
                                    "Seek forward ignored: format does not support seeking"
                                );
                            }
                            Err(e) => {
                                tracing::error!("Seek forward failed: {}", e);
                            }
                            Ok(actual_pos) => {
                                self.state.core.elapsed = actual_pos;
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
                    if in_retro_intro || self.state.core.is_loopback || self.state.core.is_mic {
                        // No-Op
                    } else {
                        let seek_delta = Duration::from_secs(5);
                        if self.state.core.elapsed < seek_delta {
                            tracing::debug!(
                                "Seek backward ignored: seek position before start of track"
                            );
                        } else {
                            let new_pos = self.state.core.elapsed - seek_delta;
                            match self.audio.seek(new_pos) {
                                Err(crate::audio::seek::SeekError::UnsupportedSeek) => {
                                    tracing::debug!(
                                        "Seek backward ignored: format does not support seeking"
                                    );
                                }
                                Err(e) => {
                                    tracing::error!("Seek backward failed: {}", e);
                                }
                                Ok(actual_pos) => {
                                    self.state.core.elapsed = actual_pos;
                                    tracing::info!(
                                        "Seek backward {}s → position: {:?}",
                                        seek_delta.as_secs(),
                                        actual_pos
                                    );
                                }
                            }
                        }
                    }
                }
                KeyEvent::NextTrack => {
                    if in_retro_intro || self.state.core.is_loopback || self.state.core.is_mic {
                        // No-Op
                    } else if self.state.has_playlist()
                        && let Some(next_path) = self.state.next_track()
                    {
                        tracing::info!("Next track: {}", next_path);
                        self.audio.stop();
                        if let Err(e) =
                            load_and_play_track(&mut self.state, &mut self.audio, &next_path, true)
                        {
                            tracing::error!("Failed to load next track: {}", e);
                            self.state.transition(AppState::Paused);
                        }
                    }
                }
                KeyEvent::PreviousTrack => {
                    if in_retro_intro || self.state.core.is_loopback || self.state.core.is_mic {
                        // No-Op
                    } else if self.state.has_playlist()
                        && let Some(track_path) = self.state.previous_track()
                    {
                        tracing::info!("Previous track: {}", track_path);
                        self.audio.stop();
                        if let Err(e) =
                            load_and_play_track(&mut self.state, &mut self.audio, &track_path, true)
                        {
                            tracing::error!("Failed to load previous track: {}", e);
                            self.state.transition(AppState::Paused);
                        }
                    }
                }
                KeyEvent::VolumeUp => {
                    let new_vol = self.audio.volume_up();
                    self.state.ui.volume_hud_remaining = 1.5;
                    self.state.ui.sensitivity_hud_remaining = 0.0;
                    tracing::info!("Volume up: {:.0}%", new_vol * 100.0);
                }
                KeyEvent::VolumeDown => {
                    let new_vol = self.audio.volume_down();
                    self.state.ui.volume_hud_remaining = 1.5;
                    self.state.ui.sensitivity_hud_remaining = 0.0;
                    tracing::info!("Volume down: {:.0}%", new_vol * 100.0);
                }
                KeyEvent::ToggleInfo => {
                    self.state.cycle_info_mode();
                }
                KeyEvent::ToggleShuffle => {
                    self.state.toggle_shuffle();
                    tracing::info!("Shuffle toggled: {}", self.state.playlist.shuffle);
                }
                KeyEvent::ToggleRepeat => {
                    self.state.cycle_repeat();
                    tracing::info!("Repeat mode: {:?}", self.state.playlist.repeat_mode);
                }
                KeyEvent::PresetShuffle => {
                    self.state.toggle_preset_shuffle();
                    Self::trigger_prefetch_for_current(
                        &self.gpu_renderer,
                        &self.state,
                        &self.transient_state,
                    );
                }
                KeyEvent::PresetLock => {
                    self.state.cycle_preset_repeat();
                    tracing::info!(
                        "Preset repeat mode: {:?}",
                        self.state.preset.preset_repeat_mode
                    );
                }
                KeyEvent::PresetPrev => {
                    let target = self.state.preset.peek_prev_preset();
                    let old_index = self.gpu_renderer.active_effect_index();
                    if target != old_index && !self.is_preset_cached(target) {
                        let transition_ms = self
                            .gpu_renderer
                            .config
                            .transition_speed
                            .transition_duration_ms();
                        let mode = Self::random_transition_mode();
                        self.trigger_prefetch_index(target);
                        self.pending_preset = Some(PendingPresetSwitch {
                            target,
                            transition_ms,
                            mode,
                        });
                        tracing::info!(
                            "PresetPrev to {} deferred (not yet cached) — compiling in background",
                            target
                        );
                    } else {
                        self.state.cycle_preset_prev_with_shuffle();
                        self.activate_and_cache_effect(self.state.preset.current_preset);
                        let transition_ms = self
                            .gpu_renderer
                            .config
                            .transition_speed
                            .transition_duration_ms();
                        self.gpu_renderer.handle_preset_switch(
                            old_index,
                            self.state.preset.current_preset,
                            transition_ms / 1000.0,
                            Self::random_transition_mode(),
                        );
                        Self::trigger_prefetch_for_current(
                            &self.gpu_renderer,
                            &self.state,
                            &self.transient_state,
                        );
                        self.pending_preset = None;
                    }
                }
                KeyEvent::PresetNext => {
                    let target = self.state.preset.peek_next_preset();
                    let old_index = self.gpu_renderer.active_effect_index();
                    if target != old_index && !self.is_preset_cached(target) {
                        let transition_ms = self
                            .gpu_renderer
                            .config
                            .transition_speed
                            .transition_duration_ms();
                        let mode = Self::random_transition_mode();
                        self.trigger_prefetch_index(target);
                        self.pending_preset = Some(PendingPresetSwitch {
                            target,
                            transition_ms,
                            mode,
                        });
                        tracing::info!(
                            "PresetNext to {} deferred (not yet cached) — compiling in background",
                            target
                        );
                    } else {
                        self.state.cycle_preset_with_shuffle();
                        self.activate_and_cache_effect(self.state.preset.current_preset);
                        let transition_ms = self
                            .gpu_renderer
                            .config
                            .transition_speed
                            .transition_duration_ms();
                        self.gpu_renderer.handle_preset_switch(
                            old_index,
                            self.state.preset.current_preset,
                            transition_ms / 1000.0,
                            Self::random_transition_mode(),
                        );
                        Self::trigger_prefetch_for_current(
                            &self.gpu_renderer,
                            &self.state,
                            &self.transient_state,
                        );
                        self.pending_preset = None;
                    }
                }
            }
        }

        // Auto-advance presets — also clamped live for safety (e.g. config hot-edit)
        // Non-blocking: if the next preset isn't cached, defer and compile it in
        // Keep preset auto-advance and beat cuts paused until the --retro
        // startup intro decrunch completes so the first preset gets its full interval.
        if self.state.ui.retro_intro_remaining > 0.0 {
            self.state.preset.last_preset_advance = Instant::now();
        }

        // Check preset auto-advance timer; if the next preset isn't cached yet,
        // wait until prefetch finishes rather than freezing the render thread.
        let preset_interval = Duration::from_secs(crate::config::cli::clamp_preset_interval(
            self.cli.preset_interval,
        ));
        let has_pending =
            self.pending_preset.is_some() || self.gpu_renderer.has_pending_transition();
        if !has_pending
            && self.state.ui.retro_intro_remaining <= 0.0
            && self.state.core.app_state == AppState::Playing
            && preset_interval.as_secs() > 0
            && self.state.preset.preset_repeat_mode != PresetRepeatMode::Off
            && self.state.preset.last_preset_advance.elapsed() >= preset_interval
        {
            let target = self.state.preset.peek_next_preset();
            let old_index = self.gpu_renderer.active_effect_index();
            if target != old_index && !self.is_preset_cached(target) {
                let transition_ms = self
                    .gpu_renderer
                    .config
                    .transition_speed
                    .transition_duration_ms();
                let mode = Self::random_transition_mode();
                self.trigger_prefetch_index(target);
                self.pending_preset = Some(PendingPresetSwitch {
                    target,
                    transition_ms,
                    mode,
                });
                tracing::info!(
                    "Auto-advance to {} deferred (not yet cached) — compiling in background",
                    target
                );
                // Don't bump last_preset_advance; poll_pending will handle it.
            } else {
                self.state.cycle_preset_with_shuffle();
                self.activate_and_cache_effect(self.state.preset.current_preset);
                let transition_ms = self
                    .gpu_renderer
                    .config
                    .transition_speed
                    .transition_duration_ms();
                self.gpu_renderer.handle_preset_switch(
                    old_index,
                    self.state.preset.current_preset,
                    transition_ms / 1000.0,
                    Self::random_transition_mode(),
                );
                tracing::info!(
                    "Auto-advanced to preset {} ({})",
                    self.state.preset.current_preset,
                    self.gpu_renderer.cached_effect_name.as_str()
                );
                Self::trigger_prefetch_for_current(
                    &self.gpu_renderer,
                    &self.state,
                    &self.transient_state,
                );
            }
        }

        // Beat-detection cuts (disabled while preset lock / auto-advance Off or retro intro is active)
        if self.state.beat_cuts.mode != BeatCutMode::Off
            && self.state.ui.retro_intro_remaining <= 0.0
            && self.state.preset.preset_repeat_mode != PresetRepeatMode::Off
        {
            let is_beat = self.audio_analysis.last_beat;
            if let Some((preset, mode)) = self.state.beat_cuts.tick(
                Duration::from_secs_f32(dt),
                is_beat,
                self.state.preset.total_presets,
            ) {
                let old_index = self.gpu_renderer.active_effect_index();
                self.state.preset.current_preset = preset;
                self.activate_and_cache_effect(preset);
                tracing::info!("{:?} to preset {}", mode, preset);
                self.gpu_renderer
                    .handle_preset_switch(old_index, preset, 0.0, 0);
                Self::trigger_prefetch_for_current(
                    &self.gpu_renderer,
                    &self.state,
                    &self.transient_state,
                );
            }
        } else if self.state.preset.preset_repeat_mode == PresetRepeatMode::Off {
            self.state.beat_cuts.glitch_timer = None;
            self.state.beat_cuts.pending_preset = None;
        }

        // Auto-advance track (never during the --retro startup intro sound)
        if !in_retro_intro
            && self.pending_retro_audio.is_none()
            && self.state.has_playlist()
            && self.audio.track_ended()
        {
            tracing::info!("Track ended — advancing to next track");
            if let Some(next_path) = self.state.next_track() {
                self.audio.stop();
                if let Err(e) =
                    load_and_play_track(&mut self.state, &mut self.audio, &next_path, true)
                {
                    tracing::error!("Failed to load next track: {}", e);
                    self.state.transition(AppState::Paused);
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

/// Cycle FFT sensitivity through the four named presets:
/// Very Low (0.1) -> Low (0.5) -> Default (1.0) -> High (2.0) -> Very Low.
fn next_sensitivity_preset(current: f32) -> (f32, &'static str) {
    const PRESETS: [(f32, &str); 4] = [
        (0.1, "Very Low"),
        (0.5, "Low"),
        (1.0, "Default"),
        (2.0, "High"),
    ];
    for &(val, label) in &PRESETS {
        if val > current + 0.05 {
            return (val, label);
        }
    }
    PRESETS[0]
}

#[cfg(test)]
mod tests {
    use super::{
        loopback_fallback_banner, mic_fallback_banner, next_sensitivity_preset,
        unix_epoch_to_utc_date,
    };
    use crate::audio::PlayerError;

    #[test]
    fn test_loopback_fallback_banner_distinguishes_wsl() {
        assert_eq!(
            loopback_fallback_banner(&PlayerError::LoopbackUnsupportedWsl),
            "Loopback not supported on WSL — use --media or --mic (demo mode)"
        );
        assert_eq!(
            loopback_fallback_banner(&PlayerError::NoDevice),
            "Loopback unavailable — no system audio detected, running in demo mode"
        );
    }

    #[test]
    fn test_mic_fallback_banner_is_concise() {
        assert_eq!(
            mic_fallback_banner(&PlayerError::NoInputDevice),
            "No microphone / audio input device detected — running in demo mode"
        );
        let err_msg =
            mic_fallback_banner(&PlayerError::BuildStream("verbose coreaudio err".into()));
        assert!(!err_msg.contains("verbose"));
        assert!(err_msg.contains("Mic unavailable"));
    }

    #[test]
    fn test_next_sensitivity_preset_cycles() {
        assert_eq!(next_sensitivity_preset(0.1), (0.5, "Low"));
        assert_eq!(next_sensitivity_preset(0.5), (1.0, "Default"));
        assert_eq!(next_sensitivity_preset(1.0), (2.0, "High"));
        assert_eq!(next_sensitivity_preset(2.0), (0.1, "Very Low"));
        assert_eq!(next_sensitivity_preset(0.0), (0.1, "Very Low"));
    }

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
