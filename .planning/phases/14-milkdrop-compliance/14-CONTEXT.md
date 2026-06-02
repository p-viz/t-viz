# Phase 14: milkdrop-compliance - Context

**Gathered:** 2026-06-02
**Status:** Ready for planning

## Phase Boundary

Make t-viz's MilkDrop (.milk) preset transpiler more compliant with project-m's reference semantics, enabling a wider range of community presets (the R-series) to render correctly. The 5 sub-tasks in `ROADMAP.md:60-72` define the scope: AST walker for `loop()`/`while()`, q1..q32 writeback, `per_pixel` capture, `sampler_worms` alias, and GLSL helper overloads. Compliance target is medium: all 17 shipped presets + a representative R-series smoke corpus.

## Implementation Decisions

### Compliance scope
- **D-01:** Compliance target is **medium** — all 17 shipped presets in `presets/milk/` plus a representative R-series smoke corpus (1–2 days of curated R-series presets). The 5 ROADMAP sub-tasks are the scope. Broader project-m parity is out of scope for this phase.

### per_pixel execution model
- **D-02:** `per_pixel` equations run as a **true per-pixel fragment-shader pass** — fullscreen quad in the warp stage's fragment shader, evaluated once per screen pixel. This adds one extra render pass per frame but matches project-m semantics. Not vertex-capture (which would lose per-pixel writes to dx/dy/cx/cy/sx/sy/warp/zoom/rot).

### q-var writeback mechanism
- **D-03:** Refactor q-var reads/writes in the warp shader to use the **existing `var<uniform> q_vars` binding directly** (no stack locals). Single storage path, no writeback step before warp exit. Requires the transpiler to recognize q1..q32 references and route them through the uniform buffer instead of generating local `var q1 = expr` declarations.

### Loop/while safety cap
- **D-04:** AST walker enforces a **strict cap of 32 iterations** for both `loop(count, body)` and `while(cond, body)`. R-series presets typically use 4–8 iterations for beat-detection chains; 32 covers all known reasonable use. Presets that exceed the cap fall back to single-iteration behavior (current behavior) with a `tracing::warn!` log entry. Hard-fail not chosen — fallback preserves the preset's visual effect with the limitation logged for diagnosis.

### Preset failure handling
- **D-05:** When a preset still fails after the 5 fixes (uses a feature we don't support, hits an unhandled edge case), keep the **cascading fallback chain in `GpuRenderer::render_frame()` as-is** (active preset → `last_successful_index` → "Equaliser Bars" built-in). The one addition: when `--dev-mode` is active, surface a one-line status in the info bar (`preset skipped: <reason>`). Default (non-dev) behavior is unchanged: log to stderr + `shader-errors.log` and fall back silently.

### the agent's Discretion
- Sub-task execution order: ROADMAP states "AST walker first (highest impact, unblocks the entire R-series)" — planner should sequence accordingly.
- Test strategy for the R-series smoke corpus: not discussed. Planner may add new integration tests or extend `test_milk_presets_compilation` as appropriate.
- Hot-reload integration with the AST walker / per_pixel pass: not discussed. Plausibly needs to trigger re-transpilation, but the existing `HotReloadHandler` flow likely covers it.
- How the loop/while AST walker re-enters the body for iteration: implementation detail (recursive `eval_with_context_mut` vs explicit iteration loop), not a vision-level choice.

## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Phase description & project context
- `.planning/ROADMAP.md:60-72` — Phase 14 description with the 5 sub-tasks verbatim
- `.planning/PROJECT.md` — Project core value, v0.85 shipped milestone, v0.85 Key Decisions (especially "all CONCERNS.md items in scope" pattern)
- `.planning/STATE.md` — Current state (v0.85 shipped, planning next milestone)

### Existing code — where the fixes live
- `src/shaders/math_context.rs:139-168` — `loop()` and `while()` functions, currently single-iteration only. **The site of D-04 (AST walker).**
- `src/shaders/math_engine.rs` — `MathEngine` with `per_frame_ast`, `per_vertex_ast`, `custom_wave_per_frame_ast`, `custom_shape_per_frame_ast`. `run_per_frame` at line 369 is the main entry. **D-04 and D-02 integrate here.**
- `src/shaders/equation_parser.rs` — `parse_to_elements`, `parse_equations` (line 123) build the AST nodes that the AST walker will operate on. **Foundation for D-04.**
- `src/shaders/milkdrop_rewriter.rs` — Existing regex/byte-level rewriter (`rewrite_buffer_expressions`). Pattern reference for D-03's q-var refactor.
- `src/shaders/milkdrop_template.wgsl.in:11-16` — `MilkDropUniforms` struct with q1..q32 fields and `@group(0) @binding(25) var<uniform> q_vars`. **D-03 keeps this binding; no new binding required.**
- `src/shaders/warp_mesh.rs` — `generate_warp_mesh` (line 9) currently runs `per_vertex_ast` against the 32×24 grid. **D-02 changes the model: per_pixel runs in fragment shader, not the mesh.**
- `src/shaders/milkdrop.rs:296-304` — Preset parser routes `per_vertex_` AND `per_pixel_` keys to the same `temp_per_vertex` slot. **D-02 requires this routing to be split.**
- `src/shaders/milkdrop.rs:484-552` — GLSL preamble construction including `sampler_fw_main` and `sampler_noise_lq` defines. **D-04's sampler_worms alias goes here.**
- `src/shaders/transpile.rs` — GLSL→WGSL transpilation pipeline. **D-05 (max(vec2, scalar) overloads) lives in the GLSL helper set added here.**
- `src/vis/dynamic_effect.rs:787-793` — Per-frame pipeline: `engine.run_per_frame()`, read `fDecay`, upload q1..q32 to GPU uniform buffer. **D-03 simplifies this upload by folding the writes into the binding directly.**
- `src/vis/dynamic_effect.rs:261` — MilkDrop uniform buffer initialization comment (q1..q32).

### Preset test corpus
- `presets/milk/MilkDrop2077.0003.milk:684` — References `sampler sampler_worms;` (unresolved). **Direct test case for D-04 sampler_worms alias.**
- `presets/milk/MilkDrop2077.0008.milk:69` — Same sampler_worms reference.
- `presets/milk/MilkDrop2077.0009.milk:680` — Same sampler_worms reference.
- `presets/milk/` — All 17 .milk files are the smoke corpus. 143 references to `q1..q32` assignments; 3 use `sampler_worms`; 0 use `loop()` or `while()` in shipped presets (R-series smoke corpus is where those will appear).

### Reuse and architecture
- `.planning/codebase/ARCHITECTURE.md` — System overview, RenderGraph DAG pipeline, `MathEngine` role, `DynamicEffect` multi-pass design.
- `.planning/codebase/CONCERNS.md:141-149` — Security item 1: expression evaluator exposes arbitrary computation. **Informs D-04's strict cap choice (security stance already established).**

## Existing Code Insights

### Reusable Assets
- **`MathEngine` struct** (`src/shaders/math_engine.rs:24-28`) — Already stores parsed ASTs (`per_frame_ast`, `per_vertex_ast`, etc.). The AST walker (D-04) operates on these existing AST nodes; no new parse path needed.
- **`evalexpr::Node` type** — Already the AST node type. `Node::eval_with_context_mut` is the entry point. AST walker for `loop`/`while` can be a recursive `eval_with_context_mut` that re-enters the body N times.
- **`MilkDropUniforms` struct** (`src/shaders/milkdrop_template.wgsl.in:11-16`) — Already declares q1..q32 as a `var<uniform>`. D-03 reuses this binding; no struct changes needed.
- **`GpuRenderer` cascading fallback** (`src/renderer/gpu.rs:264-268`) — Already implements the chain D-05 wants to preserve. No structural change required.
- **`VertexContext`** (`src/shaders/vertex_context.rs`) — Provides per-vertex local-var context. Reference for D-02's per-pixel context (analogous structure: per-fragment local-var scope).
- **`rewrite_buffer_expressions`** (`src/shaders/milkdrop_rewriter.rs`) — Existing regex/byte-level rewriter. Pattern reference for D-03 (replace `q1 = expr` in warp shader with `q_vars.q1 = expr`).

### Established Patterns
- **Regex-based preprocessing** before Naga transpilation (`src/shaders/transpile.rs`, `src/shaders/milkdrop_rewriter.rs`) — D-05's GLSL helper overloads follow this pattern: inject `#define max(a,b) ...` style macros into the GLSL preamble before Naga sees it.
- **LazyLock<Regex> statics** — All regex moved to `LazyLock` statics (v0.8). New regex for D-03/D-05 must follow this pattern, not compile per-call.
- **AST nodes stored on the engine** (`src/shaders/math_engine.rs:24-28`) — Per-frame, per-vertex, custom-wave-per-frame, custom-shape-per-frame ASTs all pre-parsed once. D-04 follows the same pattern: no per-frame parse.
- **catch_unwind around effect init** — Existing safety net for shader panics. D-04's AST walker should integrate within the same `catch_unwind` boundary.
- **`.unwrap_or_else(|e| e.into_inner())`** — Mutex poison recovery pattern, used everywhere. D-04/D-03 should follow this for any new mutex use.

### Integration Points
- **`GpuRenderer::render_frame()`** — Multi-pass pipeline (Decay → Geometry → Warp → Composite) calls `effect.update()` and `effect.render()`. D-02 adds a per-pixel pass between Geometry and Warp (or as part of Warp's fragment stage). D-03's q-var refactor changes what `effect.update()` uploads.
- **`DynamicEffect` (`src/vis/dynamic_effect.rs`)** — The struct that wraps a MilkDrop preset as a `VisualEffect`. All 5 sub-tasks' transpiler changes flow through here. The multi-pass orchestration is in `milkdrop_pipelines.rs`.
- **`EffectRegistry::get_or_compile_effect()`** — On-demand compilation. If a preset's transpilation fails (e.g., AST walker detects a syntactic edge case), the registry currently logs the error and falls back. D-04's stricter behavior (cap exceeded → fallback) integrates here.
- **`HotReloadHandler`** — File watcher triggers re-transpilation. Any new transpilation step (D-03 q-var refactor, D-05 max overload) must be invoked on hot-reload too, not just initial load.

## Specific Ideas

- D-02's per-pixel pass: consider reusing the warp stage's fullscreen quad and adding a per-fragment block, rather than introducing a separate render pass with its own pipeline. This keeps pipeline count low.
- D-03's q-var refactor: since the binding is already declared as a flat struct, the transpilation can use a single regex that rewrites `q(\d+)\s*=` → `q_vars.q$1 =` and `q(\d+)` (read) → `q_vars.q$1` (read). The `q_vars` field types are all `f32` so no type-coercion issues.
- D-04's AST walker: project-m semantics treat `loop(N, body)` as evaluating body N times with state persisting across iterations. The walker needs to call `eval_with_context_mut` on the body AST node N times against the *same* `HashMapContext` (mutable across iterations). This is the missing capability of the current evalexpr-based implementation.
- D-05's `--dev-mode` info bar: the `info_bar` module (`src/transport/`) already has a status-line rendering path. Adding a transient "preset skipped: <reason>" message is a small addition; the existing info mode state machine can carry it.
- For the R-series smoke corpus: focus on presets that exercise `loop()`/`while()` (none in the 17 shipped), `sampler_worms` (3 in shipped), q-var writes in the warp shader (likely many), and `per_pixel` writes to dx/dy (likely some). The corpus should hit each of the 5 sub-tasks at least once.

## Deferred Ideas

None — discussion stayed within phase scope. The 5 ROADMAP sub-tasks are the boundary; broader project-m parity, full R-series coverage, and architectural overhauls (e.g. rewriting the math engine in a non-evalexpr language) are out of scope and belong in their own future phases.

---

*Phase: 14-milkdrop-compliance*
*Context gathered: 2026-06-02*
