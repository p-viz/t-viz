use std::collections::HashMap;

use evalexpr::*;

use crate::fft::features::AudioFeatures;
use crate::shaders::math_context::{get_context_f64, get_map_f64};
use crate::shaders::vertex_context::VertexContext;
use crate::shaders::vertex_types::{DynamicDrawCall, GeometryVertex};

pub fn evaluate_waves(
    context: &HashMapContext,
    features: &AudioFeatures,
    custom_wave_per_frame_ast: &[Vec<Node>; 4],
    custom_wave_per_point_ast: &[Vec<Node>; 4],
    custom_wave_states: &mut [HashMap<String, Value>; 4],
    custom_wave_t_vars: &mut [[f64; 8]; 4],
    out_vertices: &mut Vec<GeometryVertex>,
    out_draw_calls: &mut Vec<DynamicDrawCall>,
) {
    for w_idx in 0..4 {
        let enabled_key = format!("wavecode_{}_enabled", w_idx);
        let enabled = get_context_f64(context, &enabled_key, 0.0) != 0.0;
        if !enabled { continue; }

        let w_r = get_context_f64(context, &format!("wavecode_{}_r", w_idx), 1.0);
        let w_g = get_context_f64(context, &format!("wavecode_{}_g", w_idx), 1.0);
        let w_b = get_context_f64(context, &format!("wavecode_{}_b", w_idx), 1.0);
        let w_a = get_context_f64(context, &format!("wavecode_{}_a", w_idx), 1.0);
        let w_x = get_context_f64(context, &format!("wavecode_{}_x", w_idx), 0.5);
        let w_y = get_context_f64(context, &format!("wavecode_{}_y", w_idx), 0.5);
        let samples = get_context_f64(context, &format!("wavecode_{}_samples", w_idx), 512.0) as usize;
        let samples = samples.clamp(1, 1024);
        let b_spectrum = get_context_f64(context, &format!("wavecode_{}_bspectrum", w_idx), 0.0) != 0.0;
        let w_mode = get_context_f64(context, &format!("wavecode_{}_mode", w_idx), 1.0) as usize;
        let b_use_dots = if w_mode == 0 {
            true
        } else {
            get_context_f64(context, &format!("wavecode_{}_busedots", w_idx), 0.0) != 0.0
        };
        let b_draw_thick = get_context_f64(context, &format!("wavecode_{}_bdrawthick", w_idx), 0.0) != 0.0;
        let b_additive = get_context_f64(context, &format!("wavecode_{}_badditive", w_idx), 0.0) != 0.0;
        let scaling = get_context_f64(context, &format!("wavecode_{}_scaling", w_idx), 1.0);
        let smoothing = get_context_f64(context, &format!("wavecode_{}_smoothing", w_idx), 0.0);
        let sep = get_context_f64(context, &format!("wavecode_{}_sep", w_idx), 1.0) as usize;

        let mut wave_frame_vars = custom_wave_states[w_idx].clone();
        wave_frame_vars.insert("r".to_string(), Value::Float(w_r));
        wave_frame_vars.insert("g".to_string(), Value::Float(w_g));
        wave_frame_vars.insert("b".to_string(), Value::Float(w_b));
        wave_frame_vars.insert("a".to_string(), Value::Float(w_a));
        wave_frame_vars.insert("x".to_string(), Value::Float(w_x));
        wave_frame_vars.insert("y".to_string(), Value::Float(w_y));
        for i in 1..=8 {
            let t_name = format!("t{}", i);
            if !wave_frame_vars.contains_key(&t_name) {
                wave_frame_vars.insert(t_name, Value::Float(custom_wave_t_vars[w_idx][i - 1]));
            }
        }

        {
            let mut wave_frame_ctx = VertexContext {
                local_vars: &mut wave_frame_vars,
                parent: context,
            };

            for node in &custom_wave_per_frame_ast[w_idx] {
                let _res: Result<Value, EvalexprError> = node.eval_with_context_mut(&mut wave_frame_ctx);
            }
        }

        custom_wave_states[w_idx] = wave_frame_vars.clone();

        let f_r = get_map_f64(&wave_frame_vars, "r", w_r);
        let f_g = get_map_f64(&wave_frame_vars, "g", w_g);
        let f_b = get_map_f64(&wave_frame_vars, "b", w_b);
        let f_a = get_map_f64(&wave_frame_vars, "a", w_a);
        for i in 1..=8 {
            custom_wave_t_vars[w_idx][i - 1] = get_map_f64(&wave_frame_vars, &format!("t{}", i), 0.0);
        }

        let mut smoothed_val_l = 0.0;
        let mut smoothed_val_r = 0.0;

        let mut point_vars = wave_frame_vars.clone();
        point_vars.insert("r".to_string(), Value::Float(f_r));
        point_vars.insert("g".to_string(), Value::Float(f_g));
        point_vars.insert("b".to_string(), Value::Float(f_b));
        point_vars.insert("a".to_string(), Value::Float(f_a));
        point_vars.insert("x".to_string(), Value::Float(w_x));
        point_vars.insert("y".to_string(), Value::Float(w_y));
        for k in 1..=8 {
            point_vars.insert(format!("t{}", k), Value::Float(custom_wave_t_vars[w_idx][k - 1]));
        }

        let mut wave_vertices = Vec::with_capacity(samples);

        for i in 0..samples {
            let sample_val = i as f64 / (samples.max(2) - 1) as f64;
            let audio_idx = ((sample_val * 511.0).round() as usize).clamp(0, 511);
            let audio_idx2 = (audio_idx + sep).min(511);

            let (raw_audio_l, raw_audio_r) = if b_spectrum {
                (
                    features.milkdrop_bins_l[audio_idx] as f64,
                    features.milkdrop_bins_r[audio_idx2] as f64,
                )
            } else {
                (
                    features.waveform_l[audio_idx] as f64,
                    features.waveform_r[audio_idx2] as f64,
                )
            };

            smoothed_val_l = smoothed_val_l * smoothing + raw_audio_l * (1.0 - smoothing);
            smoothed_val_r = smoothed_val_r * smoothing + raw_audio_r * (1.0 - smoothing);

            point_vars.insert("sample".to_string(), Value::Float(sample_val));
            point_vars.insert("value1".to_string(), Value::Float(smoothed_val_l * scaling));
            point_vars.insert("value2".to_string(), Value::Float(smoothed_val_r * scaling));

            if b_spectrum {
                point_vars.insert("x".to_string(), Value::Float(sample_val));
                point_vars.insert("y".to_string(), Value::Float(0.5));
            } else {
                point_vars.insert("x".to_string(), Value::Float(w_x));
                point_vars.insert("y".to_string(), Value::Float(w_y));
            }

            {
                let mut point_ctx = VertexContext {
                    local_vars: &mut point_vars,
                    parent: context,
                };

                for node in &custom_wave_per_point_ast[w_idx] {
                    let _res: Result<Value, EvalexprError> = node.eval_with_context_mut(&mut point_ctx);
                }
            }

            let px = get_map_f64(&point_vars, "x", if b_spectrum { sample_val } else { w_x });
            let py = get_map_f64(&point_vars, "y", if b_spectrum { 0.5 } else { w_y });
            let pr = get_map_f64(&point_vars, "r", f_r);
            let pg = get_map_f64(&point_vars, "g", f_g);
            let pb = get_map_f64(&point_vars, "b", f_b);
            let pa = get_map_f64(&point_vars, "a", f_a);

            wave_vertices.push(GeometryVertex {
                position: [(px * 2.0 - 1.0) as f32, (py * 2.0 - 1.0) as f32],
                color: [pr as f32, pg as f32, pb as f32, pa as f32],
            });
        }

        custom_wave_states[w_idx] = point_vars;

        if !wave_vertices.is_empty() {
            let pipeline_type = match (b_use_dots, b_additive) {
                (true, true) => "point_additive",
                (true, false) => "point",
                (false, true) => "line_additive",
                (false, false) => "line",
            }.to_string();

            let offset = out_vertices.len() as u32;
            let count = wave_vertices.len() as u32;
            out_vertices.extend(wave_vertices);

            let pt_name = pipeline_type.clone();
            out_draw_calls.push(DynamicDrawCall {
                pipeline_type: pt_name.clone(),
                vertex_offset: offset,
                vertex_count: count,
            });

            if b_draw_thick && !b_use_dots {
                out_draw_calls.push(DynamicDrawCall {
                    pipeline_type: pt_name,
                    vertex_offset: offset,
                    vertex_count: count,
                });
            }
        }
    }
}
