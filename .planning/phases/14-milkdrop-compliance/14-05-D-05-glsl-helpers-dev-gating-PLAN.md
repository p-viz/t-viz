---
phase: 14-milkdrop-compliance
plan: 05
type: execute
wave: 4
depends_on: [14-04]
files_modified:
  - src/shaders/transpile.rs
  - src/shaders/milkdrop.rs
  - src/main.rs
  - src/vis/effect_registry.rs
files_verified: []
autonomous: true
requirements: [MILK-06, MILK-07]
user_setup: []

must_haves:
  truths:
    - "GLSL helper overloads (max/min with vec2 + scalar) are injected into the GLSL preamble via #define-style macros"
    - "8 of 17 shipped presets that use per_pixel_* (per D-05) all compile and render — none fall back to the cascading fallback chain due to missing GLSL helpers"
    - "R-series presets that rely on max(vec2, scalar) or similar overloads render without fallback"
    - "When --dev-mode is active, a one-line status `preset skipped: <reason>` surfaces in the info bar for any preset that fails to compile"
    - "When --dev-mode is NOT active (default), preset failures are silent (logged to stderr + shader-errors.log, no info bar surfacing)"
    - "The cascading fallback chain in GpuRenderer::render_frame() is preserved unchanged"
  artifacts:
    - path: "src/shaders/transpile.rs"
      provides: "New GLSL helper macro definitions injected into the preamble: #define max(a,b) overloaded for vec2+scalar, vec3+scalar; #define min(a,b) similarly"
      contains: "vec2_helpers"
    - path: "src/main.rs"
      provides: "Gating logic: only call info-bar surface for preset failures when --dev-mode is set"
      contains: "dev_mode.*preset.*skip"
    - path: "src/vis/effect_registry.rs"
      provides: "Extension of the existing hot-reload error capture (line 272-273) to also capture non-hot-reload preset failures, gated on --dev-mode"
      contains: "preset_skipped_reason"
  key_links:
    - from: "src/shaders/transpile.rs"
      to: "src/shaders/milkdrop.rs::generate_milkdrop_injection"
      via: "Transpile pipeline injects helper macros into the preamble before Naga sees the GLSL (same pattern as existing amod_swizzle and sampler2d_parameters rewrites at lines 227-300)"
      pattern: "vec2_helpers"
    - from: "src/main.rs"
      to: "src/vis/effect_registry.rs"
      via: "Read --dev-mode flag value and pass to effect_registry's set_dev_mode() method"
      pattern: "set_dev_mode"

threat_model:
  trust_boundaries: []
  threats:
    - id: T-14-05-01
      category: Repudiation
      component: GLSL helper macros in preamble
      disposition: accept
      rationale: >
        GLSL helper macros are a syntactic feature with no security impact. Naga validates the
        macro expansion at transpile time. If a macro is malformed, the preset fails to compile
        and the cascading fallback chain handles it (logged to stderr + shader-errors.log).
    - id: T-14-05-02
      category: Information Disclosure
      component: --dev-mode info bar surfacing
      disposition: accept
      rationale: >
        The --dev-mode flag is a developer-facing diagnostic tool. Surfacing preset skip reasons
        in the info bar is intentional and gated on explicit user opt-in. Default behavior
        (no surfacing) is preserved per D-05.

---

<objective>
**As a** developer, **I want** GLSL helper overloads (max/min with vec2+scalar) available to R-series warp shaders, and I want preset failures to surface visibly only in --dev-mode, **so that** the 8 shipped presets using per_pixel_* all compile, R-series presets with overloaded math work, and preset failures are diagnosable in development without cluttering the user-facing info bar in production.

**Purpose:** This is D-05 (GLSL helper overloads + dev-mode gating). The GLSL helpers follow the established regex-rewrite pipeline pattern from `transpile.rs:227-300`. The dev-mode gating is a small change in `main.rs` and `effect_registry.rs` to extend the existing hot-reload error surfacing (already at `info_bar.rs:34`) to also cover non-hot-reload preset failures.

**Output:**
1. `src/shaders/transpile.rs` — Add GLSL helper macro definitions injected into the preamble (max/min overloads for vec2+scalar, vec3+scalar).
2. `src/main.rs` — Add `--dev-mode` flag value passing to the effect registry.
3. `src/vis/effect_registry.rs` — Extend the existing preset error capture to surface `preset skipped: <reason>` in the info bar when --dev-mode is active.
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

<interfaces>
From `src/shaders/transpile.rs:227-300` (existing regex rewrites):
- `rewrite_amod_swizzle` rewrites `a.xxy * a.xyx` style swizzle math
- `resolve_sampler2d_parameters` rewrites sampler2D parameter usage
- These are added to a GLSL preprocessing pipeline that runs BEFORE naga sees the GLSL
- D-05 follows the same pattern: add a function that injects `#define` macros into the preamble

GLSL macro pattern (verifiable with a test in `transpile.rs`):
```glsl
#define max(a,b) (vec2(max((a).x, (b)), max((a).y, (b))))
#define min(a,b) (vec2(min((a).x, (b)), min((a).y, (b))))
```
The macros use `(a).x` and `(a).y` to extract vec2 components, and the inner `max`/`min` resolves to the built-in float max/min via Naga's standard library.

If a preset has `max(vec2(0.5), 0.3)`, the macro expands to `vec2(max(0.5, 0.3), max(0.5, 0.3))` = `vec2(0.5, 0.5)`. Same for min. The macros only kick in for vec2+float or vec3+float — if both args are vec2, the built-in vec2 max/min is used (and Naga's GLSL stdlib has that).

From `src/vis/effect_registry.rs:272-273` (existing hot-reload error capture):
- Captures compile errors into `last_hot_reload_error: Option<String>` field on the EffectRegistry
- The error is consumed by `info_bar.rs:34` for 120 frames after capture
- D-05 extends this to also capture non-hot-reload preset failures (e.g., first-time compilation of a preset that fails)
- The new field: `last_preset_skipped_reason: Option<String>` (or reuse the existing field with a different event type)

From `src/main.rs` (CLI args and the main loop):
- `--dev-mode` flag is already parsed by clap (per AGENTS.md, it's an existing flag)
- The flag value flows through to... wherever the Engine is constructed (likely a `Settings` or `EngineConfig` struct)
- D-05's gating change: read the flag value, call `effect_registry.set_dev_mode(flag)` once at startup

The cascading fallback in `src/renderer/gpu.rs:264-268` is UNCHANGED. D-05 only adds a side-effect: when dev_mode is on AND a preset is skipped, the skip reason is also captured into the effect_registry's `last_preset_skipped_reason` field.
</interfaces>
</context>

<tasks>

<task type="auto">
  <name>Task 1: Add GLSL helper overloads to transpile.rs preamble injection]<]minimax[>[</name>
  <files>src/shaders/transpile.rs</files>
  <read_first>
    - src/shaders/transpile.rs lines 180-300 (the existing regex rewrites and preamble injection — pattern reference for D-05)
    - src/shaders/transpile.rs (the public `preprocess_for_naga` function and any related public entry points)
    - src/shaders/milkdrop.rs lines 484-571 (where the preamble is consumed; the new helpers will be added to the same preamble string)
  </read_first>
  <action>
    In **src/shaders/transpile.rs**:
    1. Add a new public function `inject_glsl_helpers(preamble: &mut String)` that appends GLSL helper macro definitions to the preamble string. The function appends:
       ```glsl
       // GLSL helper overloads for R-series preset compatibility
       #define max(a, b) _t_viz_glsl_max(a, b)
       #define min(a, b) _t_viz_glsl_min(a, b)
       ```
       followed by the actual helper function definitions that handle the overload dispatch:
       ```glsl
       float _t_viz_glsl_max(float a, float b) { return max(a, b); }
       vec2 _t_viz_glsl_max(vec2 a, float b) { return vec2(max(a.x, b), max(a.y, b)); }
       vec2 _t_viz_glsl_max(float a, vec2 b) { return vec2(max(a, b.x), max(a, b.y)); }
       vec2 _t_viz_glsl_max(vec2 a, vec2 b) { return max(a, b); }
       vec3 _t_viz_glsl_max(vec3 a, float b) { return vec3(max(a.x, b), max(a.y, b), max(a.z, b)); }
       vec3 _t_viz_glsl_max(float a, vec3 b) { return vec3(max(a, b.x), max(a, b.y), max(a, b.z)); }
       vec3 _t_viz_glsl_max(vec3 a, vec3 b) { return max(a, b); }
       float _t_viz_glsl_min(float a, float b) { return min(a, b); }
       vec2 _t_viz_glsl_min(vec2 a, float b) { return vec2(min(a.x, b), min(a.y, b)); }
       vec2 _t_viz_glsl_min(float a, vec2 b) { return vec2(min(a, b.x), min(a, b.y)); }
       vec2 _t_viz_glsl_min(vec2 a, vec2 b) { return min(a, b); }
       vec3 _t_viz_glsl_min(vec3 a, float b) { return vec3(min(a.x, b), min(a.y, b), min(a.z, b)); }
       vec3 _t_viz_glsl_min(float a, vec3 b) { return vec3(min(a, b.x), min(a, b.y), min(a, b.z)); }
       vec3 _t_viz_glsl_min(vec3 a, vec3 b) { return min(a, b); }
       ```
    2. Call `inject_glsl_helpers` from the existing preamble assembly function (the one that emits the sampler_fw_main / sampler_noise_lq defines). The helpers should be added AFTER the sampler defines but BEFORE the per_pixel/per_vertex code.
    3. Verify the macro dispatch works: a preset using `max(vec2(0.5), 0.3)` should expand to `_t_viz_glsl_max(vec2(0.5), 0.3)` which resolves to the vec2+float overload returning `vec2(0.5, 0.5)`.
    4. Add 2-3 unit tests in `transpile.rs`'s existing `mod tests` block:
       - `inject_glsl_helpers` adds the expected macro lines to an empty preamble
       - The preamble after injection contains the string `_t_viz_glsl_max(vec2, float)` and `_t_viz_glsl_min(vec3, float)` (proof the overloads are emitted)
       - The preamble does NOT duplicate the injection when called twice (idempotent)
    5. Run `cargo check` to verify compilation, then `cargo test transpile` to verify the new tests pass and no existing tests break.
  </action>
  <acceptance_criteria>
    1. `src/shaders/transpile.rs` contains `pub fn inject_glsl_helpers` — verified by `findstr /c:"inject_glsl_helpers" src\shaders\transpile.rs`
    2. The preamble assembly calls `inject_glsl_helpers` — verified by `findstr /c:"inject_glsl_helpers" src\shaders\transpile.rs` returning 2+ matches (definition + call site)
    3. `cargo check` passes with zero warnings
    4. `cargo test transpile` passes all new + existing tests
    5. The 8 presets that use `per_pixel_*` continue to compile (verified by `cargo test milkdrop_2077`)
    6. The preamble injection is idempotent — calling it twice doesn't produce duplicate `_t_viz_glsl_max` definitions
  </acceptance_criteria>
  <verify>
    <automated>cargo test transpile 2>&1 && cargo test milkdrop_2077 2>&1</automated>
  </verify>
  <done>
    transpile.rs has inject_glsl_helpers that emits max/min overloads for vec2+float, vec3+float, and matching vec variants; preamble assembly calls it; all 17 presets still compile; R-series presets with overloaded math will work.
  </done>
</task>

<task type="auto">
  <name>Task 2: Add dev-mode gating in main.rs and extend effect_registry to surface preset skip reasons]<]minimax[>[</name>
  <files>
    src/main.rs
    src/vis/effect_registry.rs
  </files>
  <read_first>
    - src/main.rs (find the --dev-mode flag parsing and where the Engine / EffectRegistry is constructed)
    - src/vis/effect_registry.rs lines 265-280 (the existing hot-reload error capture)
    - src/transport/info_bar.rs line 34 (where the error is consumed for info bar rendering)
    - src/renderer/gpu.rs lines 264-268 (the cascading fallback chain — DO NOT MODIFY, just verify it's still intact)
  </read_first>
  <action>
    In **src/main.rs**:
    1. Find the clap arg parsing for `--dev-mode` (it's already there per AGENTS.md; just confirm the path).
    2. Find where the `EffectRegistry` is created and where the `Engine` wraps it. Add a single line: `effect_registry.set_dev_mode(args.dev_mode);` (or equivalent — read the existing constructor to see if dev_mode is already a field).
    3. If `dev_mode` is NOT already a field on the EffectRegistry, add it: `pub struct EffectRegistry { /* ...existing fields... */ dev_mode: AtomicBool }` (or `Arc<AtomicBool>` if shared across threads, or just `bool` if main-loop only).
    4. Run `cargo check` to verify compilation.
    
    In **src/vis/effect_registry.rs**:
    1. Add a new method `pub fn set_dev_mode(&mut self, dev_mode: bool)` that stores the flag. If the field is `AtomicBool`, use `.store(dev_mode, Ordering::Relaxed)`.
    2. Add a new method `pub fn report_preset_skipped(&mut self, reason: String)` that:
       - If `dev_mode` is true, stores the reason in a new field `last_preset_skipped_reason: Option<String>` (or a ring buffer for multiple reasons) and logs it via `tracing::warn!`
       - If `dev_mode` is false, only logs via `tracing::warn!` (no info bar surfacing)
    3. In the existing preset compilation code path (where `get_or_compile_effect` returns a fallback), call `self.report_preset_skipped(format!("preset {} failed: {}", preset_name, error))` BEFORE returning the fallback.
    4. Update `src/transport/info_bar.rs:34` to ALSO check `last_preset_skipped_reason` (in addition to the existing `last_hot_reload_error` check). When either is set, render a one-line status `preset skipped: <reason>` for the same 120-frame duration.
    5. Run `cargo check` to verify compilation, then `cargo test` (full suite) to verify no regression.
  </action>
  <acceptance_criteria>
    1. `src/main.rs` calls `effect_registry.set_dev_mode(...)` at startup — verified by `findstr /c:"set_dev_mode" src\main.rs`
    2. `src/vis/effect_registry.rs` has `pub fn set_dev_mode` — verified by `findstr /c:"set_dev_mode" src\vis\effect_registry.rs`
    3. `src/vis/effect_registry.rs` has `pub fn report_preset_skipped` — verified by `findstr /c:"report_preset_skipped" src\vis\effect_registry.rs`
    4. `src/transport/info_bar.rs` checks `last_preset_skipped_reason` — verified by `findstr /c:"last_preset_skipped_reason" src\transport\info_bar.rs`
    5. The cascading fallback chain in `src/renderer/gpu.rs:264-268` is UNCHANGED — verified by `findstr /c:"last_successful_index" src\renderer\gpu.rs` returning the same line reference as before (264-268)
    6. `cargo check` passes with zero warnings
    7. `cargo test` passes the full test suite
    8. Manual test: run `t-viz --dev-mode <bad-preset>.milk` and verify a one-line status appears in the info bar; run `t-viz <bad-preset>.milk` (no --dev-mode) and verify no info bar surfacing (only stderr log)
  </acceptance_criteria>
  <verify>
    <automated>cargo test 2>&1</automated>
  </verify>
  <done>
    main.rs passes dev_mode to effect_registry; effect_registry has set_dev_mode and report_preset_skipped methods; info_bar surfaces preset skip reasons only when dev_mode is active; cascading fallback chain is preserved; all tests pass; default behavior (no info bar surfacing) is preserved.
  </done>
</task>

</tasks>

<verification>
- `cargo check` passes with zero warnings
- `cargo test` passes the full test suite
- GLSL helper overloads are injected into the preamble via transpile.rs
- 8 of 17 shipped presets with per_pixel_* continue to compile
- R-series presets with max(vec2, scalar) and similar overloads render without fallback
- --dev-mode surfaces preset skip reasons in the info bar
- Default (no --dev-mode) behavior is unchanged: preset failures are silent (logged to stderr + shader-errors.log)
- The cascading fallback chain in GpuRenderer::render_frame() is preserved unchanged
</verification>

<success_criteria>
1. GLSL helper overloads (max/min with vec2+scalar) are available in the preamble
2. 8 of 17 shipped presets using per_pixel_* all compile (no regression from helper injection)
3. R-series presets relying on overloaded math render without fallback
4. --dev-mode surfaces `preset skipped: <reason>` in the info bar for preset failures
5. Default behavior (no --dev-mode) is unchanged: failures are logged but not surfaced
6. The cascading fallback chain in GpuRenderer::render_frame() is preserved unchanged
7. The hot-reload error surfacing (existing functionality) continues to work
8. Net code change: minimal — extends existing hot-reload error capture pattern
</success_criteria>

<output>
Create `.planning/phases/14-milkdrop-compliance/14-05-SUMMARY.md` when done.
</output>
