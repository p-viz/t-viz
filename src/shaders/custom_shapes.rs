use std::collections::HashMap;

use evalexpr::*;

use crate::shaders::math_context::{get_context_f64, get_map_f64};
use crate::shaders::vertex_context::VertexContext;
use crate::shaders::vertex_types::{DynamicDrawCall, GeometryVertex};

pub fn evaluate_shapes(
    context: &HashMapContext,
    shape_per_frame_ast: &[Vec<Node>; 4],
    shape_init_states: &[HashMap<String, Value>],
    shape_states: &mut [Vec<HashMap<String, Value>>],
    out_vertices: &mut Vec<GeometryVertex>,
    out_draw_calls: &mut Vec<DynamicDrawCall>,
) {
    let aspectx = get_context_f64(context, "aspectx", 1.0);
    let aspecty = get_context_f64(context, "aspecty", 1.0);

    for s_idx in 0..4 {
        let enabled_key = format!("shapecode_{}_enabled", s_idx);
        let enabled = get_context_f64(context, &enabled_key, 0.0) != 0.0;
        if !enabled { continue; }

        let s_x = get_context_f64(context, &format!("shapecode_{}_x", s_idx), 0.5);
        let s_y = get_context_f64(context, &format!("shapecode_{}_y", s_idx), 0.5);
        let s_rad = get_context_f64(context, &format!("shapecode_{}_rad", s_idx), 0.1);
        let s_ang = get_context_f64(context, &format!("shapecode_{}_ang", s_idx), 0.0);
        let s_r = get_context_f64(context, &format!("shapecode_{}_r", s_idx), 1.0);
        let s_g = get_context_f64(context, &format!("shapecode_{}_g", s_idx), 1.0);
        let s_b = get_context_f64(context, &format!("shapecode_{}_b", s_idx), 1.0);
        let s_a = get_context_f64(context, &format!("shapecode_{}_a", s_idx), 1.0);

        let s_r2 = get_context_f64(context, &format!("shapecode_{}_r2", s_idx), s_r);
        let s_g2 = get_context_f64(context, &format!("shapecode_{}_g2", s_idx), s_g);
        let s_b2 = get_context_f64(context, &format!("shapecode_{}_b2", s_idx), s_b);
        let s_a2 = get_context_f64(context, &format!("shapecode_{}_a2", s_idx), s_a);

        let s_border_r = get_context_f64(context, &format!("shapecode_{}_border_r", s_idx), 1.0);
        let s_border_g = get_context_f64(context, &format!("shapecode_{}_border_g", s_idx), 1.0);
        let s_border_b = get_context_f64(context, &format!("shapecode_{}_border_b", s_idx), 1.0);
        let s_border_a = get_context_f64(context, &format!("shapecode_{}_border_a", s_idx), 0.0);

        let s_textured = get_context_f64(context, &format!("shapecode_{}_textured", s_idx), 0.0) != 0.0;
        let s_tex_ang = get_context_f64(context, &format!("shapecode_{}_tex_ang", s_idx), 0.0);
        let s_tex_zoom = get_context_f64(context, &format!("shapecode_{}_tex_zoom", s_idx), 1.0);
        let mut sides = get_context_f64(context, &format!("shapecode_{}_sides", s_idx), 4.0) as usize;
        sides = sides.clamp(3, 100);
        let num_inst = get_context_f64(context, &format!("shapecode_{}_num_inst", s_idx), 1.0) as usize;
        let num_inst = num_inst.clamp(1, 1024);
        let additive = get_context_f64(context, &format!("shapecode_{}_additive", s_idx), 0.0) != 0.0;
        let thick_outline = get_context_f64(context, &format!("shapecode_{}_thickoutline", s_idx), 0.0) != 0.0;

        let states_len = shape_states[s_idx].len();
        if states_len < num_inst {
            shape_states[s_idx].resize(num_inst, shape_init_states[s_idx].clone());
        }

        for inst in 0..num_inst {
            let mut local_vars = shape_states[s_idx][inst].clone();
            local_vars.insert("instance".to_string(), Value::Float(inst as f64));
            local_vars.insert("num_inst".to_string(), Value::Float(num_inst as f64));
            local_vars.insert("x".to_string(), Value::Float(s_x));
            local_vars.insert("y".to_string(), Value::Float(s_y));
            local_vars.insert("rad".to_string(), Value::Float(s_rad));
            local_vars.insert("ang".to_string(), Value::Float(s_ang));
            local_vars.insert("r".to_string(), Value::Float(s_r));
            local_vars.insert("g".to_string(), Value::Float(s_g));
            local_vars.insert("b".to_string(), Value::Float(s_b));
            local_vars.insert("a".to_string(), Value::Float(s_a));
            local_vars.insert("r2".to_string(), Value::Float(s_r2));
            local_vars.insert("g2".to_string(), Value::Float(s_g2));
            local_vars.insert("b2".to_string(), Value::Float(s_b2));
            local_vars.insert("a2".to_string(), Value::Float(s_a2));
            local_vars.insert("border_r".to_string(), Value::Float(s_border_r));
            local_vars.insert("border_g".to_string(), Value::Float(s_border_g));
            local_vars.insert("border_b".to_string(), Value::Float(s_border_b));
            local_vars.insert("border_a".to_string(), Value::Float(s_border_a));
            local_vars.insert("sides".to_string(), Value::Float(sides as f64));
            local_vars.insert("textured".to_string(), Value::Float(if s_textured { 1.0 } else { 0.0 }));
            local_vars.insert("tex_ang".to_string(), Value::Float(s_tex_ang));
            local_vars.insert("tex_zoom".to_string(), Value::Float(s_tex_zoom));

            for k in 1..=8 {
                let t_name = format!("t{}", k);
                if !local_vars.contains_key(&t_name) {
                    let val = get_context_f64(context, &t_name, 0.0);
                    local_vars.insert(t_name, Value::Float(val));
                }
            }

            {
                let mut shape_ctx = VertexContext {
                    local_vars: &mut local_vars,
                    parent: context,
                };

                for node in &shape_per_frame_ast[s_idx] {
                    let _res: Result<Value, EvalexprError> = node.eval_with_context_mut(&mut shape_ctx);
                }
            }

            shape_states[s_idx][inst] = local_vars.clone();

            let fx = get_map_f64(&local_vars, "x", s_x);
            let fy = get_map_f64(&local_vars, "y", s_y);
            let frad = get_map_f64(&local_vars, "rad", s_rad);
            let fang = get_map_f64(&local_vars, "ang", s_ang);
            let fr = get_map_f64(&local_vars, "r", s_r);
            let fg = get_map_f64(&local_vars, "g", s_g);
            let fb = get_map_f64(&local_vars, "b", s_b);
            let fa = get_map_f64(&local_vars, "a", s_a);
            let fr2 = get_map_f64(&local_vars, "r2", s_r2);
            let fg2 = get_map_f64(&local_vars, "g2", s_g2);
            let fb2 = get_map_f64(&local_vars, "b2", s_b2);
            let fa2 = get_map_f64(&local_vars, "a2", s_a2);
            let fborder_r = get_map_f64(&local_vars, "border_r", s_border_r);
            let fborder_g = get_map_f64(&local_vars, "border_g", s_border_g);
            let fborder_b = get_map_f64(&local_vars, "border_b", s_border_b);
            let fborder_a = get_map_f64(&local_vars, "border_a", s_border_a);
            let fsides = get_map_f64(&local_vars, "sides", sides as f64) as usize;
            let fsides = fsides.clamp(3, 100);
            let _ftextured = get_map_f64(&local_vars, "textured", if s_textured { 1.0 } else { 0.0 }) != 0.0;
            let _ftex_ang = get_map_f64(&local_vars, "tex_ang", s_tex_ang);
            let _ftex_zoom = get_map_f64(&local_vars, "tex_zoom", s_tex_zoom);

            let cx = fx * 2.0 - 1.0;
            let cy = fy * 2.0 - 1.0;

            let center_vertex = GeometryVertex {
                position: [cx as f32, cy as f32],
                color: [fr as f32, fg as f32, fb as f32, fa as f32],
            };

            let mut perimeter = Vec::with_capacity(fsides);
            for j in 0..fsides {
                let theta = fang + (j as f64) * 2.0 * std::f64::consts::PI / (fsides as f64);
                let vx = cx + frad * 2.0 * theta.cos() * aspectx;
                let vy = cy + frad * 2.0 * theta.sin() * aspecty;
                perimeter.push(GeometryVertex {
                    position: [vx as f32, vy as f32],
                    color: [fr2 as f32, fg2 as f32, fb2 as f32, fa2 as f32],
                });
            }

            let mut shape_vertices = Vec::with_capacity(fsides * 3);
            for j in 0..fsides {
                shape_vertices.push(center_vertex);
                shape_vertices.push(perimeter[j]);
                shape_vertices.push(perimeter[(j + 1) % fsides]);
            }

            let fill_pipeline = if additive { "shape_fill_additive" } else { "shape_fill" };
            let fill_offset = out_vertices.len() as u32;
            let fill_count = shape_vertices.len() as u32;
            out_vertices.extend(shape_vertices);

            out_draw_calls.push(DynamicDrawCall {
                pipeline_type: fill_pipeline.to_string(),
                vertex_offset: fill_offset,
                vertex_count: fill_count,
            });

            if fborder_a > 0.0 {
                let mut border_vertices = Vec::with_capacity(fsides + 1);
                for j in 0..=fsides {
                    let idx = j % fsides;
                    border_vertices.push(GeometryVertex {
                        position: perimeter[idx].position,
                        color: [fborder_r as f32, fborder_g as f32, fborder_b as f32, fborder_a as f32],
                    });
                }

                let border_pipeline = if additive { "line_additive" } else { "line" };
                let border_offset = out_vertices.len() as u32;
                let border_count = border_vertices.len() as u32;
                out_vertices.extend(border_vertices);

                out_draw_calls.push(DynamicDrawCall {
                    pipeline_type: border_pipeline.to_string(),
                    vertex_offset: border_offset,
                    vertex_count: border_count,
                });

                if thick_outline {
                    out_draw_calls.push(DynamicDrawCall {
                        pipeline_type: border_pipeline.to_string(),
                        vertex_offset: border_offset,
                        vertex_count: border_count,
                    });
                }
            }
        }
    }
}
