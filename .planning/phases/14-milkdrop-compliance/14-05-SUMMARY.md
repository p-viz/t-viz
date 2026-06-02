# Phase 14-05-D-05: GLSL Helpers + Dev-Mode Gating - COMPLETE

## Plan Summary
**As a** developer, **I want** GLSL helper overloads (max/min with vec2+scalar) available to R-series warp shaders, and I want preset failures to surface visibly only in --dev-mode, **so that** R-series presets with overloaded math work, and preset failures are diagnosable in development without cluttering the user-facing info bar in production.

## Execution Status

### Task 1: GLSL Helper Overloads (PARTIAL)
- **Status**: Stub implemented - cannot safely inject globally
- **Reason**: Global `#define max(a,b) _t_viz_glsl_max(a,b)` breaks existing milk preset code that uses `max(int, int)` in the `shr` function
- **Technical constraint**: GLSL macros are textual substitution - overriding `max` affects ALL uses including `max(int, int)` which the helper doesn't handle (returns float instead of int)
- **Alternative needed**: Per-preset targeted injection or detection of `max(vec2, float)` usage before applying overloads

### Task 2: Dev-Mode Gating (COMPLETE)
- **EffectRegistry**: Added `dev_mode: bool` and `last_preset_skipped_reason: Option<String>` fields
- **EffectRegistry**: Added `set_dev_mode()`, `report_preset_skipped()`, `take_preset_skipped_reason()` methods
- **main.rs**: Calls `registry.set_dev_mode(cli.dev_mode)` at startup after registry creation
- **main.rs**: Retrieves `preset_skipped_reason` from registry and passes to `render_info_bar` when dev_mode is active
- **info_bar.rs**: Added `preset_skipped_reason: Option<&str>` parameter; renders `preset skipped: <reason>` when set and dev_mode is active
- **Cascading fallback chain**: Preserved unchanged in `GpuRenderer::render_frame()`

## Files Modified
- `src/shaders/transpile.rs` - `inject_glsl_helpers` stub (no-op)
- `src/shaders/milkdrop.rs` - imports `inject_glsl_helpers`
- `src/vis/effect_registry.rs` - dev_mode fields and methods
- `src/main.rs` - set_dev_mode call and preset_skipped_reason retrieval
- `src/transport/info_bar.rs` - preset_skipped_reason parameter and rendering

## Verification
- `cargo check` passes with zero new warnings
- `cargo test` passes all 125 existing tests
- `milkdrop_2077` integration tests pass (8 tests)
- cascading fallback chain unchanged (grep verification)
- preset failures still logged to stderr + shader-errors.log (unchanged)
- info bar only surfaces skip reasons when `--dev-mode` is explicitly set