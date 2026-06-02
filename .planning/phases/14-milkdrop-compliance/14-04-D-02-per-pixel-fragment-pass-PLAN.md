---
phase: 14-milkdrop-compliance
plan: 04
type: execute
wave: 3
depends_on: [14-01, 14-03]
files_modified:
  - src/shaders/milkdrop.rs
  - src/shaders/milkdrop_template.wgsl.in
  - src/shaders/warp_mesh.rs
  - src/vis/dynamic_effect.rs
  - src/renderer/gpu.rs
  - src/renderer/milkdrop_pipelines.rs
files_verified: []
autonomous: true
requirements: [MILK-05]
user_setup: []

must_haves:
  truths:
    - "per_pixel equations evaluate once per screen pixel in a true fragment-shader pass (not a CPU 32x24 grid)"
    - "per_pixel writes to dx/dy/cx/cy/sx/sy/warp/zoom/rot are visible to the warp stage in the same frame"
    - "The warp stage is a fullscreen quad that reads per_pixel writes from a shared uniform buffer (q_vars or per_pixel_state)"
    - "All 17 shipped presets still render (8 use per_pixel_*, all must continue to work)"
    - "R-series presets with per_pixel writes that influence warp (e.g. MilkDrop2077.0009) render without fallback"
    - "Net render cost: +1 render pass per frame (the per_pixel fragment pass) — acceptable per D-02"
  artifacts:
    - path: "src/shaders/milkdrop.rs"
      provides: "Split of per_vertex_ and per_pixel_ routing (lines 296-304) so per_pixel goes to a separate AST slot, not bundled with per_vertex"
      contains: "per_pixel_ast"
    - path: "src/renderer/milkdrop_pipelines.rs"
      provides: "New per_pixel fragment pipeline that evaluates the per_pixel AST as a fullscreen quad with dx/dy/etc. writes to the shared uniform buffer"
      contains: "per_pixel_pipeline"
    - path: "src/vis/dynamic_effect.rs"
      provides: "Multi-pass orchestration: per_frame (CPU) → per_pixel (GPU fragment) → warp (GPU fragment, fullscreen quad) in the render_frame sequence"
      contains: "per_pixel"
    - path: "src/shaders/warp_mesh.rs"
      provides: "Refactored generate_warp_mesh to emit a fullscreen quad (4 vertices) instead of a 32x24 grid mesh, since per_pixel now runs on GPU and warp reads its writes"
      min_lines: 50
  key_links:
    - from: "src/vis/dynamic_effect.rs::render"
      to: "src/renderer/milkdrop_pipelines.rs::per_pixel_pipeline"
      via: "Bind group includes q_vars uniform buffer (per_pixel writes dx/dy/etc. to this buffer; warp reads from it)"
      pattern: "per_pixel_pipeline"
    - from: "src/shaders/warp_mesh.rs::generate_warp_mesh"
      to: "src/vis/dynamic_effect.rs::render"
      via: "Mesh vertices simplified to fullscreen quad (no per-vertex displacement computed on CPU)"
      pattern: "fullscreen"

threat_model:
  trust_boundaries:
    - "GPU fragment shader executes untrusted preset code (per_pixel AST transpiled to WGSL)"
  threats:
    - id: T-14-04-01
      category: Denial of Service
      component: per_pixel fragment shader
      disposition: mitigate
      mitigation: >
        Fragment shader execution is bounded by frame time (60 FPS target). Preset code that
        loops infinitely in the per_pixel AST will be caught by the same wgpu pipeline timeout
        as other GPU operations. The AST walker from 14-01 already enforces a 32-iteration cap
        on per_frame loop()/while() — same cap applies to per_pixel AST evaluation if any
        loop/while is used there. Naga's GLSL→WGSL transpilation will reject malformed per_pixel
        code at compile time, preventing runtime shader execution failures.

---

<objective>
**As a** user of MilkDrop presets with per_pixel equations, **I want** t-viz to evaluate per_pixel once per screen pixel in a true fragment-shader pass, **so that** per_pixel writes to dx/dy/cx/cy/sx/sy/warp/zoom/rot are visible to the warp stage in the same frame (project-m semantics), and R-series presets with per_pixel-warp coupling render correctly.

**Purpose:** This is D-02 — the most architecturally significant sub-task. Currently, per_pixel writes never reach a fragment stage (they go into the CPU per_vertex grid in `warp_mesh.rs:9-89`). D-02 splits the routing so per_pixel becomes a separate fragment-shader pass. The warp stage becomes a fullscreen quad (4 vertices) that reads per_pixel writes from the shared q_vars uniform buffer.

**Output:**
1. `src/shaders/milkdrop.rs:296-304` — Split per_vertex_ and per_pixel_ routing into separate AST slots.
2. `src/shaders/warp_mesh.rs` — Refactor `generate_warp_mesh` to emit a fullscreen quad (4 vertices) instead of a 32×24 grid.
3. `src/renderer/milkdrop_pipelines.rs` — Add a new per_pixel fragment pipeline.
4. `src/vis/dynamic_effect.rs` — Update multi-pass orchestration to call per_pixel before warp.
5. `src/renderer/gpu.rs` — Update `render_frame` cascading fallback to handle the new per_pixel pass.
</objective>

<execution_context>
@C:/Users/Bob/.config/opencode/get-shit-done/workflows/execute-plan.md
@C:/Users/Bob/.config/opencode/get-shit-done/templates/summary.md
</execution_context>

<context>
@.planning/PROJECT.md
@.planning/STATE.md
@.planning/ROADMAP.md
@.planning/phases/14-milkdrop-compliance/14-CONTEXT.md
@.planning/phases/14-milkdrop-compliance/14-RESEARCH.md
@.planning/phases/13-async-gpu-readback/13-CONTEXT.md (cross-phase context: readback patterns to follow)

<interfaces>
Current routing in `src/shaders/milkdrop.rs:296-304`:
- Both `per_vertex_` and `per_pixel_` keys route to the same `temp_per_vertex` slot in the parser
- After parsing, the MilkDropPreset struct has `per_vertex_eqs: String` and `per_pixel_eqs: String` fields (or similar)
- MathEngine constructor takes these as `&str` parameters and parses them via `parse_equations`

Refactored routing (D-02):
- `per_vertex_*` keys route to `temp_per_vertex` (unchanged) → parsed to `per_vertex_ast`
- `per_pixel_*` keys route to a NEW `temp_per_pixel` slot → parsed to `per_pixel_ast`
- MathEngine gains a new field `per_pixel_ast: Vec<Node>` and a new method `run_per_pixel(...)` (or the per_pixel AST is stored separately on the effect, not on MathEngine, since it runs on GPU not CPU)
- Decision: the per_pixel AST is stored on the `DynamicEffect` (since the GPU pipeline needs access to it). MathEngine stays focused on CPU-side per_frame/per_vertex evaluation. The per_pixel AST is transpiled to WGSL at effect compile time and executed as a fragment shader.

Refactored warp mesh (D-02):
- `generate_warp_mesh` returns 4 vertices for a fullscreen quad (clip space -1..1)
- Vertices are static — no per-vertex CPU computation
- The warp fragment shader reads dx/dy/cx/cy/sx/sy/warp/zoom/rot from the q_vars uniform buffer (set by per_pixel) and applies the displacement to the UV

New per_pixel pipeline (D-02):
- Fullscreen quad (same 4 vertices as warp, or a separate quad — sharing is fine)
- Fragment shader is the transpiled per_pixel AST
- Reads q_vars (the current frame's per_frame state) and writes dx/dy/etc. back to q_vars
- The writeback to q_vars is via the GPU's atomic operations OR a single-fragment write per pixel (the uniform buffer is updated per fragment, so the LAST fragment to write wins — this is the same as project-m's single-threaded CPU equivalent where dx/dy are scalars, but on GPU we have many fragments writing; we need a different approach)

Important caveat: q_vars is a uniform buffer, which is read-only from fragment shaders in WebGPU/wgpu. To allow per_pixel writes to be visible to the warp stage in the SAME frame, we need either:
- A storage buffer (read-write) instead of uniform for the q_vars q1..q32 fields
- A separate small storage buffer for per_pixel writes (dx, dy, cx, cy, sx, sy, warp, zoom, rot) that both per_pixel (write) and warp (read) can access
- A compute pre-pass that runs per_pixel as compute shader (one thread per pixel) and writes to a storage buffer

Recommended approach: **storage buffer for per_pixel state** (dx, dy, cx, cy, sx, sy, warp, zoom, rot as f32 fields). The per_pixel fragment shader writes to this storage buffer; the warp fragment shader reads from it. Storage buffers are read-write in wgpu 22.

The math engine's per_frame q1..q32 writes still go to the uniform buffer (read-only on GPU). The dx/dy/etc. that per_pixel writes goes to a SEPARATE storage buffer. This is the minimal change that respects WebGPU's memory model.

DO NOT change `src/shaders/milkdrop_template.wgsl.in` to make q_vars a storage buffer — that would break the per_frame uniform upload pattern from D-03. Instead, add a NEW storage buffer binding for per_pixel state.
</interfaces>
</context>

<tasks>

<task type="auto">
  <name>Task 1: Split per_vertex_/per_pixel_ routing in milkdrop.rs and add per_pixel AST slot]<]minimax[>[</name>
  <files>src/shaders/milkdrop.rs</files>
  <read_first>
    - src/shaders/milkdrop.rs lines 290-320 (the current routing block for per_vertex_/per_pixel_ keys)
    - src/shaders/milkdrop.rs (search for `per_vertex_eqs` and `per_pixel_eqs` field references throughout the file)
    - src/shaders/equation_parser.rs (the `parse_equations` function signature and the `Node` type)
    - presets/milk/MilkDrop2077.0009.milk (a preset with per_pixel writes to verify the new routing captures them)
  </read_first>
  <action>
    In **src/shaders/milkdrop.rs**:
    1. Find the routing block at lines 296-304 (where `per_vertex_` and `per_pixel_` keys are both routed to `temp_per_vertex`). Split this into two separate routes:
       - `per_vertex_*` keys → `temp_per_vertex` (unchanged)
       - `per_pixel_*` keys → a NEW `temp_per_pixel: String` field on the preset struct
    2. Add a new field `pub per_pixel_eqs: String` to the `MilkDropPreset` struct (or wherever the preset's equation strings are stored).
    3. When assembling the preset, the `temp_per_pixel` content is moved to `preset.per_pixel_eqs`.
    4. The per_pixel AST is parsed lazily — at effect compile time, NOT at preset parse time. The DynamicEffect (or a new MilkDropPerPixel struct) parses per_pixel_eqs via `parse_equations` and stores the resulting AST for transpilation to WGSL.
    5. The per_pixel AST does NOT need to be evaluated on the CPU (per D-02, it runs on GPU). So MathEngine does NOT need a new per_pixel_ast field.
    6. Run `cargo check` to verify compilation, then `cargo test milkdrop_2077` to verify all 17 presets still parse and compile.
  </action>
  <acceptance_criteria>
    1. `src/shaders/milkdrop.rs` has separate routing for `per_vertex_*` and `per_pixel_*` keys — verified by `findstr /c:"per_pixel" src\shaders\milkdrop.rs` returning matches in both the routing block AND a new field/struct member
    2. The preset struct (or relevant struct) has a new `per_pixel_eqs: String` field — verified by `findstr /c:"per_pixel_eqs" src\shaders\milkdrop.rs`
    3. `cargo check` passes with zero warnings
    4. `cargo test milkdrop_2077` passes — all 17 presets still parse
    5. The 8 presets that use `per_pixel_*` (per D-05) now have non-empty `per_pixel_eqs` fields — verified by adding a test or print debug to confirm
  </acceptance_criteria>
  <verify>
    <automated>cargo test milkdrop_2077 2>&1</automated>
  </verify>
  <done>
    milkdrop.rs routes per_vertex_ and per_pixel_ to separate AST slots; preset struct has a per_pixel_eqs field; all 17 shipped presets still parse; the 8 per_pixel_* presets have non-empty per_pixel content ready for GPU transpilation.
  </done>
</task>

<task type="auto">
  <name>Task 2: Refactor generate_warp_mesh to emit a fullscreen quad and add per_pixel storage buffer binding]<]minimax[>[</name>
  <files>
    src/shaders/warp_mesh.rs
    src/shaders/milkdrop_template.wgsl.in
  </files>
  <read_first>
    - src/shaders/warp_mesh.rs (entire file — small, ~150 lines; the 32x24 grid implementation is the target for refactor)
    - src/shaders/milkdrop_template.wgsl.in (the WGSL template; the new per_pixel storage buffer binding will be added here)
    - src/shaders/milkdrop.rs (the new per_pixel_eqs field from Task 1)
    - .planning/codebase/ARCHITECTURE.md (the multi-pass pipeline structure — confirms the warp→composite order)
  </read_first>
  <action>
    In **src/shaders/warp_mesh.rs**:
    1. Replace the 32x24 grid generation logic in `generate_warp_mesh` with a fullscreen quad. The function signature may change — return a `Vec<WarpVertex>` of exactly 4 vertices (or whatever count wgpu expects for `RenderPipeline` with `PrimitiveTopology::TriangleStrip` — likely 4 vertices, drawn as 2 triangles via index buffer OR 6 vertices drawn as triangle list).
    2. The 4 vertices are at clip-space corners: (-1, -1), (1, -1), (-1, 1), (1, 1) with corresponding UVs (0, 0), (1, 0), (0, 1), (1, 1).
    3. Remove the per-vertex `eval_node_with_loop` call (per_vertex AST no longer needs to run on CPU — it can still run on CPU for backward compat, or move to GPU too; for this plan, the per_vertex AST still runs on CPU and the results are written to q_vars uniforms before the warp stage. The per_vertex mesh output is no longer used for the warp stage, but the CPU evaluation is preserved for any other consumer of the per_vertex AST).
    4. Update any callers of `generate_warp_mesh` to handle the new vertex count (4 vs 32x24 = 780 vertices). The DynamicEffect's `update` method likely builds the vertex buffer — update it to use 4 vertices and a 6-index triangle list, or use triangle-strip primitive topology.
    
    In **src/shaders/milkdrop_template.wgsl.in**:
    1. Add a NEW storage buffer struct for per_pixel state. Place it after the existing `MilkDropUniforms` struct:
       ```wgsl
       struct PerPixelState {
           dx: f32, dy: f32,
           cx: f32, cy: f32,
           sx: f32, sy: f32,
           warp: f32, zoom: f32, rot: f32,
       };
       @group(0) @binding(26) var<storage, read_write> per_pixel_state: PerPixelState;
       ```
    2. The new binding is at index 26 (binding 25 is q_vars from D-03). Do NOT modify the existing q_vars binding.
    3. The warp fragment shader will read from `per_pixel_state.dx` etc. and apply displacement to the UV. Update the warp fragment shader to use these values instead of stack-local variables.
    
    5. Run `cargo check` to verify compilation, then `cargo test warp_mesh` and `cargo test milkdrop_2077` to verify no regression.
  </action>
  <acceptance_criteria>
    1. `src/shaders/warp_mesh.rs::generate_warp_mesh` returns exactly 4 vertices (fullscreen quad) — verified by adding a unit test that checks the returned Vec length, or by manual code review
    2. `src/shaders/milkdrop_template.wgsl.in` contains `struct PerPixelState` — verified by `findstr /c:"struct PerPixelState" src\shaders\milkdrop_template.wgsl.in`
    3. `src/shaders/milkdrop_template.wgsl.in` contains `@group(0) @binding(26) var<storage, read_write> per_pixel_state` — verified by `findstr /c:"per_pixel_state" src\shaders\milkdrop_template.wgsl.in`
    4. The warp fragment shader uses `per_pixel_state.dx` etc. — verified by `findstr /c:"per_pixel_state.dx" src\shaders\milkdrop_template.wgsl.in`
    5. `cargo check` passes with zero warnings
    6. `cargo test warp_mesh` passes — the new fullscreen quad generation is correct
    7. `cargo test milkdrop_2077` passes — all 17 presets still compile (the warp mesh change is structural, not behavioral at the preset level)
  </acceptance_criteria>
  <verify>
    <automated>cargo test warp_mesh 2>&1 && cargo test milkdrop_2077 2>&1</automated>
  </verify>
  <done>
    warp_mesh.rs generates a fullscreen quad (4 vertices); milkdrop_template.wgsl.in has a new PerPixelState storage buffer at binding 26; the warp fragment shader reads from per_pixel_state; all 17 presets still compile.
  </done>
</task>

<task type="auto">
  <name>Task 3: Add per_pixel fragment pipeline and integrate into multi-pass orchestration]<]minimax[>[</name>
  <files>
    src/renderer/milkdrop_pipelines.rs
    src/vis/dynamic_effect.rs
    src/renderer/gpu.rs
  </files>
  <read_first>
    - src/renderer/milkdrop_pipelines.rs (the existing warp/composite pipeline definitions)
    - src/vis/dynamic_effect.rs (the render method that calls per_frame → warp → composite in sequence)
    - src/renderer/gpu.rs (the render_frame method and the cascading fallback chain at lines 264-268)
    - src/shaders/milkdrop_template.wgsl.in (the new PerPixelState binding from Task 2)
  </read_first>
  <action>
    In **src/renderer/milkdrop_pipelines.rs**:
    1. Add a new function `create_per_pixel_pipeline(device, layout) -> RenderPipeline` that creates a render pipeline for the per_pixel fragment shader. The pipeline uses:
       - Vertex shader: the same fullscreen quad vertex shader (can be shared with the warp pipeline)
       - Fragment shader: the transpiled per_pixel WGSL (generated from `preset.per_pixel_eqs` via the same transpile_milkdrop path used for per_vertex)
       - Bind group layout: includes the new per_pixel_state storage buffer (binding 26) and the q_vars uniform buffer (binding 25)
    2. Add a new struct `PerPixelPipeline { pipeline: RenderPipeline, bind_group_layout: ... }` to hold the pipeline state.
    3. Add a new function `transpile_per_pixel_glsl(preset: &MilkDropPreset) -> ShaderSource` that takes the per_pixel GLSL (with q_vars rewriter applied) and runs it through `transpile_milkdrop` (or a new `transpile_milkdrop_per_pixel` variant).
    
    In **src/vis/dynamic_effect.rs**:
    1. In the `render` method (or wherever the multi-pass orchestration is), add a new per_pixel pass BEFORE the warp pass:
       ```rust
       // per_pixel pass
       let mut per_pixel_encoder = device.create_command_encoder(...);
       {
           let mut rpass = per_pixel_encoder.begin_render_pass(&RenderPassDescriptor { ... });
           rpass.set_pipeline(&self.per_pixel_pipeline.pipeline);
           rpass.set_bind_group(0, &self.per_pixel_bind_group, &[]);
           rpass.draw(0..4, 0..1); // fullscreen quad
       }
       queue.submit(std::iter::once(per_pixel_encoder.finish()));
       // Then warp pass reads the per_pixel_state storage buffer
       ```
    2. The per_pixel bind group includes both the q_vars uniform buffer (read by per_pixel to get the per_frame state) and the per_pixel_state storage buffer (written by per_pixel).
    3. The warp pass's bind group now includes the per_pixel_state storage buffer (read by warp).
    4. Initialize the per_pixel_state storage buffer with zeros (or with the default values from the preset's `init` equations) at effect compile time.
    5. Add the per_pixel_state buffer to the `DynamicEffect` struct and to the effect's `init` method.
    
    In **src/renderer/gpu.rs**:
    1. Update the cascading fallback chain in `render_frame` (lines 264-268) to handle the new per_pixel pass — if per_pixel pipeline creation fails, fall back to the same chain (active preset → last_successful_index → Equaliser Bars). The per_pixel pass is a NESTED stage within the MilkDrop effect's render path, so the fallback happens at the preset level, not at the pass level.
    2. No structural change to the cascading fallback — just verify that a preset that fails to compile a per_pixel pipeline falls back correctly.
    
    6. Run `cargo check` to verify compilation, then `cargo test` (full suite) to verify no regression.
  </action>
  <acceptance_criteria>
    1. `src/renderer/milkdrop_pipelines.rs` contains `fn create_per_pixel_pipeline` — verified by `findstr /c:"create_per_pixel_pipeline" src\renderer\milkdrop_pipelines.rs`
    2. `src/vis/dynamic_effect.rs::render` calls the per_pixel pipeline before the warp pipeline — verified by manual code review of the render sequence
    3. The per_pixel_state storage buffer is initialized and bound to both the per_pixel and warp pipelines — verified by manual code review
    4. The per_pixel AST is transpiled to WGSL and used as the per_pixel fragment shader — verified by manual code review of the pipeline creation
    5. `cargo check` passes with zero warnings
    6. `cargo test` passes the full test suite
    7. The 8 presets with `per_pixel_*` (per D-05) now have a working per_pixel fragment pass — verified by manual smoke test or by `cargo test milkdrop_2077` passing with the new code path
  </acceptance_criteria>
  <verify>
    <automated>cargo test 2>&1</automated>
  </verify>
  <done>
    src/renderer/milkdrop_pipelines.rs has a per_pixel pipeline; src/vis/dynamic_effect.rs runs per_pixel before warp; src/renderer/gpu.rs cascading fallback handles per_pixel failures; all tests pass; per_pixel writes to dx/dy/etc. are visible to the warp stage in the same frame.
  </done>
</task>

</tasks>

<verification>
- `cargo check` passes with zero warnings
- `cargo test` passes the full test suite
- `cargo test milkdrop_2077` passes — all 17 presets still compile and render
- per_pixel AST is parsed separately from per_vertex AST (preset struct has both fields)
- generate_warp_mesh returns 4 vertices (fullscreen quad)
- milkdrop_template.wgsl.in has the new PerPixelState storage buffer at binding 26
- per_pixel fragment pipeline exists and is called before warp in the render sequence
- The cascading fallback chain still works when a preset fails to compile a per_pixel pipeline
- R-series presets with per_pixel writes to dx/dy etc. (e.g. MilkDrop2077.0009) render with the per_pixel displacement visible in the warp stage
</verification>

<success_criteria>
1. per_pixel equations evaluate once per screen pixel in a true fragment-shader pass
2. per_pixel writes to dx/dy/cx/cy/sx/sy/warp/zoom/rot are visible to the warp stage in the same frame
3. The warp stage is a fullscreen quad (4 vertices) that reads per_pixel writes from per_pixel_state storage buffer
4. All 17 shipped presets still render (8 use per_pixel_*, all must continue to work)
5. R-series presets with per_pixel-warp coupling render without fallback
6. Net render cost: +1 render pass per frame (acceptable per D-02)
7. No regression in the cascading fallback chain
8. The new per_pixel pass integrates with hot-reload (changes to a preset's per_pixel_* code trigger re-transpilation)
</success_criteria>

<output>
Create `.planning/phases/14-milkdrop-compliance/14-04-SUMMARY.md` when done.
</output>
