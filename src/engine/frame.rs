use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::engine::app::VisualizerApp;
use crate::engine::state::{AppState, EngineState, TransientState};
use crate::fft::bands;
use crate::fft::eq_bins::{FFT_SIZE, LinearBinCenters};
use crate::fft::features::AudioFeatures;
use crate::renderer::{GpuError, GpuRenderer};
use crate::transport::convert;
use crate::transport::output;
use crate::transport::{
    render_help_overlay, render_info_bar, render_retro_scroller, render_status_popup,
    render_volume_popup, retro_bar_height,
};
use crate::vis::EffectRegistry;

/// Context for a single frame of processing.
pub struct FrameContext<'a> {
    pub app: &'a mut VisualizerApp,
    pub delta: Duration,
}

/// Engine gain scale applied to the sensitivity setting.
///
/// Reclassified after user testing (2026-08): the response previously
/// delivered by the "low" preset (0.5) is now the "default" (1.0).
/// Effective gain = setting × 0.5, so the tested-good response sits at
/// the default dial position and saved values keep their dial meaning.
const SENSITIVITY_SCALE: f32 = 0.5;

/// Execute one frame of the main loop: advance state, process audio, render, and output.
/// Returns `false` if the application should quit.
pub fn process_frame(ctx: FrameContext) -> bool {
    let dt = ctx.delta.as_secs_f32();
    let app: &mut VisualizerApp = ctx.app;

    if app.state.core.app_state == AppState::Playing && app.state.ui.retro_intro_remaining <= 0.0 {
        app.state.advance_time(ctx.delta);
    }
    app.shader_time += dt;
    if app.state.ui.retro_mode {
        app.state.ui.retro_time += dt;
        if app.state.ui.retro_intro_remaining > 0.0 {
            app.state.ui.retro_intro_remaining = (app.state.ui.retro_intro_remaining - dt).max(0.0);
        }
    }
    if app.state.ui.volume_hud_remaining > 0.0 {
        app.state.ui.volume_hud_remaining = (app.state.ui.volume_hud_remaining - dt).max(0.0);
    }
    if app.state.ui.sensitivity_hud_remaining > 0.0 {
        app.state.ui.sensitivity_hud_remaining =
            (app.state.ui.sensitivity_hud_remaining - dt).max(0.0);
    }

    if app.state.preset.skipped_message_frames_remaining > 0 {
        app.state.preset.skipped_message_frames_remaining = app
            .state
            .preset
            .skipped_message_frames_remaining
            .saturating_sub(1);
    }

    if app.state.ui.demo_message_frames_remaining > 0 {
        app.state.ui.demo_message_frames_remaining =
            app.state.ui.demo_message_frames_remaining.saturating_sub(1);
    }

    let hot_reload_error = app.process_transient_state();

    if !app.handle_inputs(dt) {
        return false;
    }

    if app.state.is_visualizing() {
        let is_paused = app.state.core.app_state == crate::engine::state::AppState::Paused;
        let is_glitch_cut_enabled =
            app.state.beat_cuts.mode == crate::engine::beat_cuts::BeatCutMode::GlitchCut;
        let show_glitch_paused = is_paused && is_glitch_cut_enabled;

        let mut features = app.process_audio_frame(dt);
        if features.is_none() && app.state.is_visualizing() {
            features = Some(crate::fft::features::AudioFeatures::default());
        }

        let frame_result = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let mut rendered_new_frame = false;
            if let Some(ref features) = features {
                // Smooth live audio bands for retro VU wing meters (`--retro-4`).
                let raw_lvls = [
                    features.bass,
                    features.mid,
                    features.treble,
                    features.total_energy,
                ];
                let decay = (dt * 7.0).min(1.0);
                for i in 0..4 {
                    let prev = app.state.ui.retro_audio_levels[i];
                    let target = raw_lvls[i].clamp(0.0, 1.5);
                    app.state.ui.retro_audio_levels[i] = if target > prev {
                        target
                    } else {
                        prev + (target - prev) * decay
                    };
                }
                // Set glitch render flag before render_frame so it's included in the same encoder
                app.gpu_renderer.pending_glitch_render = app.state.beat_cuts.glitch_timer.is_some()
                    || show_glitch_paused
                    || app.state.ui.retro_intro_remaining > 0.0;
                rendered_new_frame = app.render_frame(features, dt);
            }
            app.downsample_and_output(rendered_new_frame, hot_reload_error);

            if app.gpu_renderer.profiling_enabled
                && let Some(timings) = app.gpu_renderer.resolve_timestamps()
                && timings.len() >= 4
            {
                tracing::info!(
                    "GPU Timing: total={:.2}ms render={:.2}ms copy={:.2}ms overhead={:.2}ms",
                    timings.iter().sum::<f32>(),
                    timings.get(1).copied().unwrap_or(0.0),
                    timings.get(3).copied().unwrap_or(0.0),
                    timings.get(4).copied().unwrap_or(0.0),
                );
            }
        }));
        if let Err(panic_err) = frame_result {
            tracing::error!("Frame processing panicked: {:?}", panic_err);
        }
    }

    true
}

impl VisualizerApp {
    pub fn trigger_prefetch_for_current(
        gpu_renderer: &GpuRenderer,
        state: &EngineState,
        transient_state: &Arc<Mutex<TransientState>>,
    ) {
        if state.preset.total_presets <= 1 {
            return;
        }
        let next_index =
            if state.preset.preset_shuffle && !state.preset.preset_shuffle_order.is_empty() {
                let order = &state.preset.preset_shuffle_order;
                let current_pos = order
                    .iter()
                    .position(|&idx| idx == state.preset.current_preset)
                    .unwrap_or(0);
                order[(current_pos + 1) % order.len()]
            } else {
                (state.preset.current_preset + 1) % state.preset.total_presets
            };

        let prev_index =
            if state.preset.preset_shuffle && !state.preset.preset_shuffle_order.is_empty() {
                let order = &state.preset.preset_shuffle_order;
                let current_pos = order
                    .iter()
                    .position(|&idx| idx == state.preset.current_preset)
                    .unwrap_or(0);
                order[(current_pos as i32 - 1 + order.len() as i32) as usize % order.len()]
            } else {
                if state.preset.current_preset > 0 {
                    state.preset.current_preset - 1
                } else {
                    state.preset.total_presets.saturating_sub(1)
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
            Some(Arc::clone(transient_state)),
        );
        EffectRegistry::trigger_prefetch(
            Arc::clone(&effects_clone),
            prev_index,
            Arc::clone(&device_clone),
            config_clone.clone(),
            Some(Arc::clone(transient_state)),
        );
    }

    fn process_transient_state(&mut self) -> Option<String> {
        if let Ok(mut s) = self.transient_state.lock() {
            if s.hot_reload_error_frames_remaining > 0 {
                s.hot_reload_error_frames_remaining =
                    s.hot_reload_error_frames_remaining.saturating_sub(1);
            }

            let hot_reload_error = if self.cli.dev_mode.is_on() {
                if s.hot_reload_error_frames_remaining > 0 {
                    s.last_hot_reload_error.clone()
                } else {
                    s.last_hot_reload_error.take()
                }
            } else {
                if s.hot_reload_error_frames_remaining == 0 {
                    s.last_hot_reload_error.take();
                }
                None
            };

            if s.effects_dirty {
                s.effects_dirty = false;
                self.state.preset.total_presets = self.gpu_renderer.effect_count();
                if self.state.preset.current_preset >= self.state.preset.total_presets {
                    self.state.preset.current_preset = 0;
                }
                self.gpu_renderer
                    .activate_effect(self.state.preset.current_preset);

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
                    self.gpu_renderer.cached_shader_type =
                        registry.active_shader_type().to_string();
                }

                if self.state.preset.preset_shuffle {
                    self.state.preset.preset_shuffle_order =
                        (0..self.state.preset.total_presets).collect();
                    use rand::seq::SliceRandom;
                    self.state
                        .preset
                        .preset_shuffle_order
                        .shuffle(&mut rand::thread_rng());
                }

                let _ = self.gpu_renderer.clear_transition();
                Self::trigger_prefetch_for_current(
                    &self.gpu_renderer,
                    &self.state,
                    &self.transient_state,
                );
            }

            hot_reload_error
        } else {
            None
        }
    }

    pub fn process_audio_frame(&mut self, dt: f32) -> Option<AudioFeatures> {
        let sample_rate = self.audio.sample_rate() as f32;
        if (sample_rate - self.audio_analysis.current_sample_rate).abs() > 1.0 {
            self.audio_analysis.current_sample_rate = sample_rate;
            self.audio_analysis.band_config = bands::default_band_config(FFT_SIZE, sample_rate);
            self.audio_analysis.linear_centers =
                LinearBinCenters::new(sample_rate, sample_rate / 4.0);
        }

        // Drain the FFT ring buffer if the decode thread requested a clear (EOF/error)
        if self.audio.take_fft_clear_flag() {
            self.audio.fft_consumer_drain();
            self.audio_analysis.left_history.fill(0.0);
            self.audio_analysis.right_history.fill(0.0);
        }

        let available = self.audio.fft_consumer_len();
        if available == 0 && !self.audio.is_playing() {
            return None;
        }

        let (left_samples, right_samples, waveform, left_waveform, right_waveform, rms_l, rms_r) = {
            let channels = self.audio.channels() as usize;

            if available > 0 {
                let read_len = available.min(FFT_SIZE * 2);
                self.audio_analysis.read_buf[..read_len].fill(0.0);
                let n = self
                    .audio
                    .fft_consumer_pop(&mut self.audio_analysis.read_buf[..read_len]);
                let read_buf = &self.audio_analysis.read_buf[..n];

                if channels == 2 {
                    let pairs = n / 2;
                    if pairs > 0 {
                        let to_slide = pairs.min(FFT_SIZE);
                        self.audio_analysis.left_history.rotate_left(to_slide);
                        self.audio_analysis.right_history.rotate_left(to_slide);

                        let start_idx = pairs - to_slide;
                        for i in 0..to_slide {
                            self.audio_analysis.left_history[FFT_SIZE - to_slide + i] =
                                read_buf[(start_idx + i) * 2];
                            self.audio_analysis.right_history[FFT_SIZE - to_slide + i] =
                                read_buf[(start_idx + i) * 2 + 1];
                        }
                    }
                } else {
                    let to_slide = n.min(FFT_SIZE);
                    if to_slide > 0 {
                        self.audio_analysis.left_history.rotate_left(to_slide);
                        self.audio_analysis.right_history.rotate_left(to_slide);

                        let start_idx = n - to_slide;
                        self.audio_analysis.left_history[FFT_SIZE - to_slide..]
                            .copy_from_slice(&read_buf[start_idx..]);
                        self.audio_analysis.right_history[FFT_SIZE - to_slide..]
                            .copy_from_slice(&read_buf[start_idx..]);
                    }
                }
            }

            let mut left_samples = [0.0f32; FFT_SIZE];
            let mut right_samples = [0.0f32; FFT_SIZE];
            left_samples.copy_from_slice(&self.audio_analysis.left_history);
            right_samples.copy_from_slice(&self.audio_analysis.right_history);

            let mut left_waveform = [0.0f32; 512];
            let mut right_waveform = [0.0f32; 512];
            let mut waveform = [0.0f32; 512];

            left_waveform.copy_from_slice(&self.audio_analysis.left_history[FFT_SIZE - 512..]);
            right_waveform.copy_from_slice(&self.audio_analysis.right_history[FFT_SIZE - 512..]);
            for i in 0..512 {
                waveform[i] = (left_waveform[i] + right_waveform[i]) * 0.5;
            }

            let mut sum_l = 0.0f32;
            let mut sum_r = 0.0f32;
            for i in (FFT_SIZE - 512)..FFT_SIZE {
                sum_l += self.audio_analysis.left_history[i] * self.audio_analysis.left_history[i];
                sum_r +=
                    self.audio_analysis.right_history[i] * self.audio_analysis.right_history[i];
            }
            let rms_l = (sum_l / 512.0).sqrt();
            let rms_r = (sum_r / 512.0).sqrt();

            (
                left_samples,
                right_samples,
                waveform,
                left_waveform,
                right_waveform,
                rms_l,
                rms_r,
            )
        };

        let left_spectrum_ref = self.audio_analysis.fft_processor.process(&left_samples);
        let copy_len_l = left_spectrum_ref
            .len()
            .min(self.audio_analysis.left_spectrum.len());
        self.audio_analysis.left_spectrum[..copy_len_l]
            .copy_from_slice(&left_spectrum_ref[..copy_len_l]);

        let right_spectrum_ref = self.audio_analysis.fft_processor.process(&right_samples);
        let copy_len_r = right_spectrum_ref
            .len()
            .min(self.audio_analysis.right_spectrum.len());
        self.audio_analysis.right_spectrum[..copy_len_r]
            .copy_from_slice(&right_spectrum_ref[..copy_len_r]);

        for i in 0..self.audio_analysis.spectrum_copy.len() {
            self.audio_analysis.spectrum_copy[i] = rustfft::num_complex::Complex::new(
                (self.audio_analysis.left_spectrum[i].re
                    + self.audio_analysis.right_spectrum[i].re)
                    * 0.5,
                (self.audio_analysis.left_spectrum[i].im
                    + self.audio_analysis.right_spectrum[i].im)
                    * 0.5,
            );
        }

        let bands_energy = bands::compute_band_energy(
            &self.audio_analysis.spectrum_copy,
            &self.audio_analysis.band_config,
            self.audio_analysis.fft_processor.band_history_mut(),
        );

        let fft_attack = self.audio_analysis.fft_attack;
        let fft_decay = self.audio_analysis.fft_decay;
        let is_milkdrop = self.audio_analysis.is_milkdrop;
        let sensitivity = self.cli.sensitivity * SENSITIVITY_SCALE;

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

        let bins = self.audio_analysis.eq_centers.process(
            &self.audio_analysis.spectrum_copy,
            sample_rate,
            &mut self.audio_analysis.prev_eq_bins,
            0.35,
            0.35,
            &mut self.audio_analysis.eq_rolling_max,
            0.99,
            sensitivity,
            false,
            1.0,
        );

        let left_raw = self
            .audio_analysis
            .linear_centers
            .compute_raw_magnitudes(&self.audio_analysis.left_spectrum, sample_rate);
        let right_raw = self
            .audio_analysis
            .linear_centers
            .compute_raw_magnitudes(&self.audio_analysis.right_spectrum, sample_rate);

        let left_linear_bins = LinearBinCenters::smooth_and_process(
            &left_raw,
            &mut self.audio_analysis.prev_linear_bins_l,
            0.35,
            0.35,
            &mut self.audio_analysis.linear_rolling_max_l,
            0.99,
            sensitivity,
            true,
            1.0,
            false,
            true,
        );
        let right_linear_bins = LinearBinCenters::smooth_and_process(
            &right_raw,
            &mut self.audio_analysis.prev_linear_bins_r,
            0.35,
            0.35,
            &mut self.audio_analysis.linear_rolling_max_r,
            0.99,
            sensitivity,
            true,
            1.0,
            false,
            true,
        );

        let left_milkdrop_bins = LinearBinCenters::smooth_and_process(
            &left_raw,
            &mut self.audio_analysis.prev_milkdrop_bins_l,
            attack_coeff,
            decay_coeff,
            &mut self.audio_analysis.milkdrop_rolling_max_l,
            0.99,
            sensitivity * 3.2,
            false,
            10.0,
            true,
            false,
        );
        let right_milkdrop_bins = LinearBinCenters::smooth_and_process(
            &right_raw,
            &mut self.audio_analysis.prev_milkdrop_bins_r,
            attack_coeff,
            decay_coeff,
            &mut self.audio_analysis.milkdrop_rolling_max_r,
            0.99,
            sensitivity * 3.2,
            false,
            10.0,
            true,
            false,
        );

        self.audio_analysis.milkdrop_frame_count += 1;

        let mut mono_milkdrop_bins = [0.0f32; 512];
        for i in 0..512 {
            mono_milkdrop_bins[i] = (left_milkdrop_bins[i] + right_milkdrop_bins[i]) * 0.5;
        }

        let imm_bass: f32 = mono_milkdrop_bins[0..85].iter().sum();
        let imm_mid: f32 = mono_milkdrop_bins[85..170].iter().sum();
        let imm_treble: f32 = mono_milkdrop_bins[170..256].iter().sum();

        let rate_bass = (if imm_bass > self.audio_analysis.milkdrop_bass_avg {
            0.2f32
        } else {
            0.5f32
        })
        .powf(30.0 * dt);
        let rate_mid = (if imm_mid > self.audio_analysis.milkdrop_mid_avg {
            0.2f32
        } else {
            0.5f32
        })
        .powf(30.0 * dt);
        let rate_treble = (if imm_treble > self.audio_analysis.milkdrop_treble_avg {
            0.2f32
        } else {
            0.5f32
        })
        .powf(30.0 * dt);

        let rate_long = (if self.audio_analysis.milkdrop_frame_count < 50 {
            0.9f32
        } else {
            0.992f32
        })
        .powf(30.0 * dt);

        self.audio_analysis.milkdrop_bass_avg =
            self.audio_analysis.milkdrop_bass_avg * rate_bass + imm_bass * (1.0 - rate_bass);
        self.audio_analysis.milkdrop_mid_avg =
            self.audio_analysis.milkdrop_mid_avg * rate_mid + imm_mid * (1.0 - rate_mid);
        self.audio_analysis.milkdrop_treble_avg = self.audio_analysis.milkdrop_treble_avg
            * rate_treble
            + imm_treble * (1.0 - rate_treble);

        self.audio_analysis.milkdrop_bass_long_avg =
            self.audio_analysis.milkdrop_bass_long_avg * rate_long + imm_bass * (1.0 - rate_long);
        self.audio_analysis.milkdrop_mid_long_avg =
            self.audio_analysis.milkdrop_mid_long_avg * rate_long + imm_mid * (1.0 - rate_long);
        self.audio_analysis.milkdrop_treble_long_avg = self.audio_analysis.milkdrop_treble_long_avg
            * rate_long
            + imm_treble * (1.0 - rate_long);

        let bass_rel = if self.audio_analysis.milkdrop_bass_long_avg.abs() < 0.001 {
            1.0f32
        } else {
            imm_bass / self.audio_analysis.milkdrop_bass_long_avg
        };
        let mid_rel = if self.audio_analysis.milkdrop_mid_long_avg.abs() < 0.001 {
            1.0f32
        } else {
            imm_mid / self.audio_analysis.milkdrop_mid_long_avg
        };
        let treble_rel = if self.audio_analysis.milkdrop_treble_long_avg.abs() < 0.001 {
            1.0f32
        } else {
            imm_treble / self.audio_analysis.milkdrop_treble_long_avg
        };

        let bass_att = if self.audio_analysis.milkdrop_bass_long_avg.abs() < 0.001 {
            1.0f32
        } else {
            self.audio_analysis.milkdrop_bass_avg / self.audio_analysis.milkdrop_bass_long_avg
        };
        let mid_att = if self.audio_analysis.milkdrop_mid_long_avg.abs() < 0.001 {
            1.0f32
        } else {
            self.audio_analysis.milkdrop_mid_avg / self.audio_analysis.milkdrop_mid_long_avg
        };
        let treble_att = if self.audio_analysis.milkdrop_treble_long_avg.abs() < 0.001 {
            1.0f32
        } else {
            self.audio_analysis.milkdrop_treble_avg / self.audio_analysis.milkdrop_treble_long_avg
        };

        let total_energy_rel = bass_rel + mid_rel + treble_rel;
        let total_energy_att = bass_att + mid_att + treble_att;

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let secs = now.as_secs();
        let nanos = now.subsec_nanos() as f32 / 1_000_000_000.0;
        let (year, month, day) = crate::engine::app::unix_epoch_to_utc_date(secs as i64);
        let seconds_since_midnight = (secs % 86400) as f32 + nanos;
        let i_date = [
            year as f32,
            month as f32,
            day as f32,
            seconds_since_midnight,
        ];

        self.audio_analysis.is_milkdrop = is_milkdrop;

        let mut features = AudioFeatures::from_band_energy(&bands_energy);
        features.set_bins(bins);
        features.set_linear_bins(left_linear_bins, right_linear_bins);
        features.set_milkdrop_bins(left_milkdrop_bins, right_milkdrop_bins);
        features.set_waveforms(waveform, left_waveform, right_waveform);
        features.set_i_audio_level(rms_l, rms_r);
        features.set_i_date(i_date);

        if is_milkdrop {
            features.bass_rel = bass_rel;
            features.mid_rel = mid_rel;
            features.treble_rel = treble_rel;
            features.total_energy_rel = total_energy_rel;
            features.set_milkdrop_attenuation(bass_att, mid_att, treble_att, total_energy_att);
        } else {
            features.set_milkdrop_attenuation(
                features.bass,
                features.mid,
                features.treble,
                features.total_energy,
            );
        }

        let is_beat = self.audio_analysis.beat_detector.detect(&features);
        features.set_beat(is_beat);
        self.audio_analysis.last_beat = is_beat;

        if is_beat {
            tracing::debug!("Beat detected!");
        }

        Some(features)
    }

    pub fn render_frame(&mut self, features: &AudioFeatures, dt: f32) -> bool {
        let elapsed_secs = self.shader_time;
        match self.gpu_renderer.render_frame(
            features,
            elapsed_secs,
            dt,
            self.audio_analysis.is_milkdrop,
        ) {
            Ok(()) => true,
            Err(e) => {
                tracing::error!("GPU render error: {:?}", e);
                false
            }
        }
    }

    pub fn downsample_and_output(
        &mut self,
        rendered_new_frame: bool,
        hot_reload_error: Option<String>,
    ) {
        if self.transport.should_render() {
            let mut readback_ok = !rendered_new_frame;

            if rendered_new_frame {
                match self.gpu_renderer.readback_pixels(&mut self.pixel_buffer) {
                    Ok(()) => {
                        readback_ok = true;
                    }
                    Err(GpuError::NotReady) => {}
                    Err(e) => {
                        tracing::error!("GPU readback error: {:?}", e);
                    }
                }
                self.gpu_renderer.advance_readback_cycle();
            }

            if readback_ok {
                let grid_h = self.transport.grid.height();
                let bar_rows = if self.state.ui.retro_mode {
                    retro_bar_height(grid_h, self.state.ui.info_mode)
                } else if self.state.ui.info_mode != crate::engine::state::InfoBarMode::Hidden
                    && grid_h > 1
                {
                    1
                } else {
                    0
                };
                let effect_rows = grid_h.saturating_sub(bar_rows).max(1);
                convert::pixels_to_grid_rows(
                    &self.pixel_buffer,
                    self.gpu_renderer.config.width,
                    self.gpu_renderer.config.height,
                    &mut self.transport.grid,
                    effect_rows,
                    &self.transport.capabilities,
                    &self.transport.glyph_renderer,
                );
                let filename = if self.state.core.is_loopback {
                    "Loopback Audio"
                } else if self.state.core.is_mic {
                    "Mic Input"
                } else if self.state.core.is_demo {
                    "Demo Mode"
                } else {
                    self.state
                        .playlist
                        .current_file
                        .as_deref()
                        .unwrap_or("Demo Mode")
                };
                let play_state = if self.state.core.is_loopback || self.state.core.is_mic {
                    ">"
                } else {
                    match self.state.core.app_state {
                        AppState::Playing => ">",
                        AppState::Paused => "||",
                        _ => ">>",
                    }
                };
                let (active_preset_name, active_shader_type) =
                    if self.state.beat_cuts.glitch_timer.is_some()
                        || (self.state.core.app_state == crate::engine::state::AppState::Paused
                            && self.state.beat_cuts.mode
                                == crate::engine::beat_cuts::BeatCutMode::GlitchCut)
                    {
                        ("decrunching", "Preset")
                    } else {
                        (
                            self.gpu_renderer.cached_effect_name.as_str(),
                            self.gpu_renderer.cached_shader_type.as_str(),
                        )
                    };
                let preset_skipped_reason = if self.cli.dev_mode.is_on() {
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
                if self.state.ui.retro_mode {
                    let is_decrunching = self.state.beat_cuts.glitch_timer.is_some()
                        || (self.state.core.app_state == crate::engine::state::AppState::Paused
                            && self.state.beat_cuts.mode
                                == crate::engine::beat_cuts::BeatCutMode::GlitchCut);
                    render_retro_scroller(
                        &mut self.transport.grid,
                        filename,
                        play_state,
                        self.state.core.elapsed,
                        self.state.playlist.track_duration,
                        self.state.ui.info_mode,
                        self.state.playlist.track_meta.as_ref(),
                        self.state.playlist.shuffle,
                        self.state.playlist.repeat_mode,
                        self.gpu_renderer.cached_effect_name.as_str(),
                        self.gpu_renderer.cached_shader_type.as_str(),
                        self.state.preset.preset_shuffle,
                        self.state.preset.preset_repeat_mode,
                        self.state.core.is_loopback,
                        self.state.core.is_mic,
                        self.state.core.is_demo,
                        is_decrunching,
                        self.state.ui.retro_time,
                        self.state.ui.retro_audio_levels,
                    );
                } else {
                    render_info_bar(
                        &mut self.transport.grid,
                        filename,
                        play_state,
                        self.state.core.elapsed,
                        self.state.playlist.track_duration,
                        self.state.ui.info_mode,
                        self.state.playlist.track_format.as_ref(),
                        self.state.playlist.track_meta.as_ref(),
                        self.state.playlist.shuffle,
                        self.state.playlist.repeat_mode,
                        self.state.preset.preset_repeat_mode,
                        self.state.preset.preset_shuffle,
                        active_preset_name,
                        self.state.ui.info_scroll,
                        active_shader_type,
                        self.state.preset.skipped_presets_count,
                        self.state.preset.skipped_message_frames_remaining,
                        hot_reload_error.as_deref(),
                        preset_skipped_reason.as_deref(),
                        self.state.core.is_loopback,
                        self.state.core.is_mic,
                        self.state.core.is_demo,
                        self.state.ui.demo_message_frames_remaining,
                        self.state.ui.demo_message_text,
                    );
                }
                if self.state.ui.show_help {
                    render_help_overlay(&mut self.transport.grid);
                } else if self.state.ui.volume_hud_remaining > 0.0 {
                    render_volume_popup(&mut self.transport.grid, self.audio.volume(), bar_rows);
                } else if self.state.ui.sensitivity_hud_remaining > 0.0 {
                    render_status_popup(
                        &mut self.transport.grid,
                        &self.state.ui.sensitivity_hud_label,
                        bar_rows,
                    );
                }
                let _ = output::write_grid(
                    &self.transport.grid,
                    Some(&self.transport.previous_grid),
                    &mut self.transport.stdout,
                );
                std::mem::swap(&mut self.transport.grid, &mut self.transport.previous_grid);
            }
        }
    }
}
