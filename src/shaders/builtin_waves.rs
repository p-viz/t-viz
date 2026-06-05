use evalexpr::*;

use crate::fft::features::AudioFeatures;
use crate::shaders::math_context::get_context_f64;
use crate::shaders::vertex_types::{DynamicDrawCall, GeometryVertex};

pub fn evaluate_builtin_wave(
    context: &HashMapContext,
    features: &AudioFeatures,
    aspectx: f64,
    aspecty: f64,
    out_vertices: &mut Vec<GeometryVertex>,
    out_draw_calls: &mut Vec<DynamicDrawCall>,
) {
    // When fshader >= 1.0, the preset is shader-driven and the built-in wave
    // should not render (projectM parity). Custom waves/shapes with their own
    // enabled flags are unaffected.
    let fshader = get_context_f64(context, "fshader", 0.0);
    if fshader >= 1.0 { return; }

    let wave_a = get_context_f64(context, "wave_a", get_context_f64(context, "fwavealpha", 1.0));
    if wave_a <= 0.0 { return; }

    let wave_mode = get_context_f64(context, "nwavemode", 0.0) as usize;
    let mut wave_r = get_context_f64(context, "wave_r", 1.0);
    let mut wave_g = get_context_f64(context, "wave_g", 0.0);
    let mut wave_b = get_context_f64(context, "wave_b", 0.0);
    let wave_x = get_context_f64(context, "wave_x", 0.5);
    let wave_y = get_context_f64(context, "wave_y", 0.5);
    let wave_scale = get_context_f64(context, "fwavescale", 1.0);
    let wave_mystery = get_context_f64(context, "fwavenwaveparam", get_context_f64(context, "wave_mystery", 0.0));
    let b_maximize = get_context_f64(context, "bmaximizewavecolor", 1.0) != 0.0;
    let b_additive = get_context_f64(context, "badditivewaves", get_context_f64(context, "badditivewave", 0.0)) != 0.0;
    let b_dots = get_context_f64(context, "bwaveusedots", 0.0) != 0.0;
    let b_wave_thick = get_context_f64(context, "bwavethick", 0.0) != 0.0;
    let b_mod_alpha = get_context_f64(context, "bmodwavealphabyvolume", 0.0) != 0.0;
    let wave_smoothing = get_context_f64(context, "fwavesmoothing", 0.0).clamp(0.0, 1.0);

    if b_maximize && wave_r == 0.0 && wave_g == 0.0 && wave_b == 0.0 {
        wave_r = get_context_f64(context, "bass", 1.0);
        wave_g = get_context_f64(context, "mid", 1.0);
        wave_b = get_context_f64(context, "treble", 1.0);
    }

    let vol_factor = if b_mod_alpha {
        (features.bass_rel + features.mid_rel + features.treble_rel) as f64 * 0.33
    } else {
        1.0
    };
    let final_alpha = (wave_a * vol_factor).clamp(0.0, 1.0) as f32;

    let max_comp = wave_r.max(wave_g).max(wave_b);
    let (cr, cg, cb) = if b_maximize && max_comp > 0.0 {
        let scale = 1.0 / max_comp;
        ((wave_r * scale) as f32, (wave_g * scale) as f32, (wave_b * scale) as f32)
    } else {
        (wave_r as f32, wave_g as f32, wave_b as f32)
    };

    let samples = 512;
    let mut wave_vertices = Vec::with_capacity(samples);

    let is_double_helix = wave_mode == 7;
    let vertex_count = if is_double_helix { samples * 2 } else { samples };

    let mut smoothed_val = 0.0;

    for i in 0..vertex_count {
        let is_right_channel = is_double_helix && (i % 2 == 1);
        let sample_idx = i / (if is_double_helix { 2 } else { 1 });
        let sample_val = sample_idx as f64 / (samples.max(2) - 1) as f64;

        let raw_audio = features.waveform[sample_idx.min(511)] as f64;
        // First-sample warmup so fWaveSmoothing=1.0 doesn't lock the built-in
        // waveform to 0 (see also custom_waves.rs).
        smoothed_val = if i == 0 {
            raw_audio
        } else {
            smoothed_val * wave_smoothing + raw_audio * (1.0 - wave_smoothing)
        };
        let audio_val = smoothed_val;

        let mut px = wave_x;
        let mut py = wave_y;

        match wave_mode {
            0 => {
                let angle = sample_val * std::f64::consts::PI * 2.0 + wave_mystery;
                let radius = 0.2 + audio_val * 0.3 * wave_scale;
                px += angle.cos() * radius * aspectx;
                py += angle.sin() * radius * aspecty;
            }
            1 => {
                px = sample_val;
                py = wave_y + audio_val * 0.3 * wave_scale;
            }
            2 => {
                let angle = sample_val * std::f64::consts::PI * 8.0 + wave_mystery;
                let radius = sample_val * 0.4 + audio_val * 0.15 * wave_scale;
                px += angle.cos() * radius * aspectx;
                py += angle.sin() * radius * aspecty;
            }
            3 => {
                let noise_x = ((sample_val * 12345.456 + wave_mystery * 100.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                let noise_y = ((sample_val * 67890.123 + wave_mystery * 50.0 + 1.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                let jitter = 0.1 + audio_val.abs() * 0.3 * wave_scale;
                px = (wave_x - 0.5 + (noise_x - 0.5) * jitter * 2.0).clamp(0.0, 1.0);
                py = (wave_y - 0.5 + (noise_y - 0.5) * jitter * 2.0).clamp(0.0, 1.0);
            }
            4 => {
                let beat_strength = audio_val.abs() * 2.0 * wave_scale;
                let angle = sample_val * std::f64::consts::PI * 2.0 + wave_mystery;
                let radius = 0.02 + beat_strength * 0.02;
                px += angle.cos() * radius * aspectx;
                py += angle.sin() * radius * aspecty;
            }
            5 => {
                px = sample_val;
                let deflection = audio_val * 0.3 * wave_scale;
                py = if audio_val >= 0.0 {
                    wave_y - deflection
                } else {
                    wave_y + deflection
                };
            }
            6 => {
                px = wave_x + audio_val * 0.3 * wave_scale;
                py = sample_val;
            }
            7 => {
                let channel_offset = if is_right_channel { std::f64::consts::PI } else { 0.0 };
                let angle = sample_val * std::f64::consts::PI * 2.0 + channel_offset + wave_mystery;
                let radius = 0.25 + audio_val * 0.2 * wave_scale;
                px += angle.cos() * radius * aspectx;
                py += angle.sin() * radius * aspecty;
            }
            _ => {
                px = sample_val;
                py = wave_y + audio_val * 0.2 * wave_scale;
            }
        }

        wave_vertices.push(GeometryVertex {
            position: [(px * 2.0 - 1.0) as f32, (py * 2.0 - 1.0) as f32],
            color: [cr, cg, cb, final_alpha],
        });
    }

    if !wave_vertices.is_empty() {
        let pipeline_type = match (b_dots, b_additive) {
            (true, true) => "point_additive",
            (true, false) => "point",
            (false, true) => "line_additive",
            (false, false) => "line",
        }.to_string();

        let offset = out_vertices.len() as u32;
        let count = wave_vertices.len() as u32;
        out_vertices.extend(wave_vertices);

        let pt_builtin = pipeline_type.clone();
        out_draw_calls.push(DynamicDrawCall {
            pipeline_type: pt_builtin.clone(),
            vertex_offset: offset,
            vertex_count: count,
        });

        if b_wave_thick && !b_dots {
            out_draw_calls.push(DynamicDrawCall {
                pipeline_type: pt_builtin,
                vertex_offset: offset,
                vertex_count: count,
            });
        }
    }
}
