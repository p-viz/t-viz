use std::collections::HashMap;

use evalexpr::*;

use crate::shaders::math_context::{eval_node_with_fallback, get_context_f64};
use crate::shaders::vertex_context::VertexContext;
use crate::shaders::vertex_types::WarpVertex;

/// D-02: Generate a fullscreen-quad mesh (4 vertices) for the warp pass.
///
/// Previously this function generated a 32x24 grid (4608 vertices) where
/// the per_vertex AST ran on the CPU and the warp fragment shader
/// rendered the displaced grid. This has been replaced with a static
/// fullscreen quad — the per_vertex AST is still evaluated on the CPU
/// (preserved for any other consumer), but its output is no longer used
/// to build the warp mesh. Instead, the warp fragment shader now reads
/// per_pixel writes (dx, dy, zoom, rot, etc.) from the q_vars storage
/// buffer and applies the displacement per-pixel.
///
/// The per_vertex AST is still evaluated to maintain backward compat —
/// any preset that writes to e.g. `zoom = ...` in per_vertex will still
/// set zoom in the CPU context, which feeds into the q_vars storage
/// buffer upload. R-series presets that only use per_pixel_* won't be
/// affected by this change (per_vertex is empty for them).
pub fn generate_warp_mesh(
    per_vertex_ast: &[Node],
    context: &HashMapContext,
    grid_w: u32,
    grid_h: u32,
) -> Vec<WarpVertex> {
    // D-02: ignore the grid parameters; we always emit 4 fullscreen-quad
    // vertices. The parameters are kept in the signature so callers don't
    // need to change, and they are documented as unused.
    let _ = (grid_w, grid_h);

    // D-02: per_vertex AST is still evaluated on the CPU so that any
    // side-effects (modifying zoom/dx/dy/etc. in the HashMapContext) are
    // preserved. The evaluation runs against a representative vertex
    // (center, 0.5, 0.5) so any per_vertex-side writes happen, but the
    // results are NOT used to build the warp mesh anymore — the warp
    // fragment shader reads from q_vars directly.
    if !per_vertex_ast.is_empty() {
        // Use a representative vertex position (center of the screen)
        // so the per_vertex AST has well-defined x, y, rad, ang values.
        let vx = 0.5_f64;
        let vy = 0.5_f64;
        let aspectx = get_context_f64(context, "aspectx", 1.0);
        let aspecty = get_context_f64(context, "aspecty", 1.0);
        let dx_c = vx - get_context_f64(context, "cx", 0.5);
        let dy_c = vy - get_context_f64(context, "cy", 0.5);
        let dx_c_scaled = dx_c * aspectx;
        let dy_c_scaled = dy_c * aspecty;
        let rad = (dx_c_scaled * dx_c_scaled + dy_c_scaled * dy_c_scaled).sqrt();
        let ang = dy_c_scaled.atan2(dx_c_scaled);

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
            // D-04: AST walker enables loop()/while() in per_vertex
            // expressions. Transparent for other statements. The cap is
            // enforced per-call inside the walker, so a per_vertex that
            // happens to be expensive is still bounded.
            let _ = eval_node_with_fallback(node, &mut v_context);
        }
        // Result: any per_vertex writes to zoom/dx/dy/etc. are now in
        // the parent context (since VertexContext's local_vars shadows
        // the parent for reads but writes propagate up). The next
        // get_context_f64 call from the engine will pick them up.
    }

    // Emit a fullscreen quad: 6 vertices (2 triangles) at clip-space corners.
    // UVs are the unwarped texture coordinates (0..1) — the warp
    // fragment shader will apply the displacement (per-pixel).
    vec![
        // Triangle 1: top-left, bottom-left, top-right
        WarpVertex { position: [-1.0,  1.0], uv: [0.0, 0.0] },
        WarpVertex { position: [-1.0, -1.0], uv: [0.0, 1.0] },
        WarpVertex { position: [ 1.0,  1.0], uv: [1.0, 0.0] },
        // Triangle 2: top-right, bottom-left, bottom-right
        WarpVertex { position: [ 1.0,  1.0], uv: [1.0, 0.0] },
        WarpVertex { position: [-1.0, -1.0], uv: [0.0, 1.0] },
        WarpVertex { position: [ 1.0, -1.0], uv: [1.0, 1.0] },
    ]
}
