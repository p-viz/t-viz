use std::collections::HashMap;

use evalexpr::*;

use crate::shaders::math_context::{eval_node_with_loop, get_context_f64};
use crate::shaders::vertex_context::VertexContext;
use crate::shaders::vertex_types::WarpVertex;

pub fn generate_warp_mesh(
    per_vertex_ast: &[Node],
    context: &HashMapContext,
    grid_w: u32,
    grid_h: u32,
) -> Vec<WarpVertex> {
    let mut vertices = Vec::new();

    // Standard variables computed in per_frame
    let frame_zoom = get_context_f64(context, "zoom", 1.0);
    let frame_zoomexp = get_context_f64(context, "zoomexp", 1.0);
    let frame_rot = get_context_f64(context, "rot", 0.0);
    let frame_warp = get_context_f64(context, "warp", 0.0);
    let frame_cx = get_context_f64(context, "cx", 0.5);
    let frame_cy = get_context_f64(context, "cy", 0.5);
    let frame_dx = get_context_f64(context, "dx", 0.0);
    let frame_dy = get_context_f64(context, "dy", 0.0);
    let frame_sx = get_context_f64(context, "sx", 1.0);
    let frame_sy = get_context_f64(context, "sy", 1.0);

    // We build a grid of grid_w x grid_h cells, which means (grid_w+1) x (grid_h+1) vertices.
    for y_idx in 0..grid_h {
        for x_idx in 0..grid_w {
            let pts = [
                (x_idx, y_idx),
                (x_idx + 1, y_idx),
                (x_idx, y_idx + 1),
                (x_idx, y_idx + 1),
                (x_idx + 1, y_idx),
                (x_idx + 1, y_idx + 1),
            ];

            for (cx_idx, cy_idx) in pts {
                let u_norm = cx_idx as f64 / grid_w as f64;
                let v_norm = cy_idx as f64 / grid_h as f64;

                // Compute vertex variables
                let vx = u_norm;
                let vy = v_norm;
                let dx_c = vx - frame_cx;
                let dy_c = vy - frame_cy;
                let aspectx = get_context_f64(context, "aspectx", 1.0);
                let aspecty = get_context_f64(context, "aspecty", 1.0);
                let dx_c_scaled = dx_c * aspectx;
                let dy_c_scaled = dy_c * aspecty;
                let rad = (dx_c_scaled * dx_c_scaled + dy_c_scaled * dy_c_scaled).sqrt();
                let ang = dy_c_scaled.atan2(dx_c_scaled);

                let mut v_zoom = frame_zoom;
                let mut v_zoomexp = frame_zoomexp;
                let mut v_rot = frame_rot;
                let mut v_warp = frame_warp;
                let mut v_cx = frame_cx;
                let mut v_cy = frame_cy;
                let mut v_dx = frame_dx;
                let mut v_dy = frame_dy;
                let mut v_sx = frame_sx;
                let mut v_sy = frame_sy;

                if !per_vertex_ast.is_empty() {
                    let mut local_vars = HashMap::with_capacity(16);
                    local_vars.insert("x".to_string(), Value::Float(vx));
                    local_vars.insert("y".to_string(), Value::Float(vy));
                    local_vars.insert("rad".to_string(), Value::Float(rad));
                    local_vars.insert("ang".to_string(), Value::Float(ang));

                    let mut v_context = VertexContext {
                        local_vars: &mut local_vars,
                        parent: context,
                    };

                    for node in per_vertex_ast {
                        // D-04: AST walker enables loop()/while() in
                        // per_vertex expressions. Transparent for other
                        // statements. The cap is enforced per-call inside
                        // the walker, so a per_vertex that happens to be
                        // expensive is still bounded.
                        let _ = eval_node_with_loop(node, &mut v_context);
                    }

                    // Read back modified parameters
                    v_zoom = get_context_f64(&v_context, "zoom", v_zoom);
                    v_zoomexp = get_context_f64(&v_context, "zoomexp", v_zoomexp);
                    v_rot = get_context_f64(&v_context, "rot", v_rot);
                    v_warp = get_context_f64(&v_context, "warp", v_warp);
                    v_cx = get_context_f64(&v_context, "cx", v_cx);
                    v_cy = get_context_f64(&v_context, "cy", v_cy);
                    v_dx = get_context_f64(&v_context, "dx", v_dx);
                    v_dy = get_context_f64(&v_context, "dy", v_dy);
                    v_sx = get_context_f64(&v_context, "sx", v_sx);
                    v_sy = get_context_f64(&v_context, "sy", v_sy);
                }

                // Apply warp calculation
                let mut dx_center = vx - v_cx;
                let mut dy_center = vy - v_cy;

                // Apply zoom & zoomexp
                if v_zoom != 1.0 || v_zoomexp != 1.0 {
                    let zoom_pow = if v_zoomexp != 1.0 {
                        v_zoom.powf(v_zoomexp.powf(rad * 2.0 - 1.0))
                    } else {
                        v_zoom
                    };
                    if zoom_pow != 0.0 {
                        dx_center /= zoom_pow;
                        dy_center /= zoom_pow;
                    }
                }

                // Apply rotation
                if v_rot != 0.0 {
                    let cos_r = v_rot.cos();
                    let sin_r = v_rot.sin();
                    let rx = dx_center * cos_r - dy_center * sin_r;
                    let ry = dx_center * sin_r + dy_center * cos_r;
                    dx_center = rx;
                    dy_center = ry;
                }

                // Apply scale
                if v_sx != 1.0 && v_sx != 0.0 { dx_center /= v_sx; }
                if v_sy != 1.0 && v_sy != 0.0 { dy_center /= v_sy; }

                // Apply warp noise term (high frequency warp distortion)
                if v_warp > 0.0 {
                    dx_center += (u_norm * 30.0 + v_norm * 25.0).sin() * 0.002 * v_warp;
                    dy_center += (u_norm * 25.0 + v_norm * 30.0).cos() * 0.002 * v_warp;
                }

                // Translate back and apply shifts
                let warped_u = dx_center + v_cx - v_dx;
                let warped_v = dy_center + v_cy + v_dy;

                let pos_x = (u_norm as f32) * 2.0 - 1.0;
                let pos_y = (v_norm as f32) * 2.0 - 1.0;

                vertices.push(WarpVertex {
                    position: [pos_x, -pos_y],
                    uv: [warped_u as f32, warped_v as f32],
                });
            }
        }
    }

    vertices
}
