---
phase: 14-milkdrop-compliance
plan: 04
subsystem: shaders
tags: [milkdrop, wgsl, naga, per-pixel, fragment-pass, D-02]

# Dependency graph
requires:
  - phase: 14-milkdrop-compliance research
    provides: D-02 per_pixel fragment pass — true fragment-shader pass for per-pixel equations
  - phase: 14-01
    provides: AST split parsing structure
  - phase: 14-03
    provides: q_vars storage buffer
provides:
  - "True per-pixel fragment shader pass evaluating per_pixel equations once per screen pixel"
  - "Support for custom GLSL math helpers (above, below, equal, sigmoid, bnot, bor, band, shr, shl, b2n, inv, rand, atan2)"
  - "Robust scoping via direct inlining of preset equations into GLSL main()"
  - "Parsing and rewriting of nested hlsl_if/hlsl_int blocks to map semicolons to comma expressions"
  - "Dynamic local variable declaration scanning to prevent Naga compilation errors on undeclared variables"
affects:
  - "Presets with per_pixel_* equations (e.g. MilkDrop2077.0001/.0004/.0009)"
  - "Warp shader displacement phase which now consumes per_pixel writes from the q_vars storage buffer"

# Tech tracking
tech-stack:
  added: []
  patterns:
    - "Direct inlining of preset arithmetic inside the main() body to avoid global/local GLSL visibility conflicts"
    - "Recursive AST/parenthesis parsing to rewrite semicolon statements inside function arguments to comma expressions"
    - "Dynamic scanning and auto-declaration of local variables in transpiled GLSL templates"

key-files:
  created:
    - .planning/phases/14-milkdrop-compliance/14-04-SUMMARY.md
  modified:
    - src/shaders/milkdrop.rs
    - src/shaders/mod.rs
    - src/shaders/loader.rs
    - src/vis/dynamic_effect.rs
    - src/vis/milkdrop_pipelines.rs

key-decisions:
  - "Inline equations inside main(): Kept all local coordinate systems (x, y, rad, ang) in the same lexical scope, avoiding complex function argument passing in GLSL."
  - "Recursive if-rewriting: Converted internal semicolons to commas within hlsl_if arguments, wrapping block statements in parentheses so they act as C-style comma expressions."
  - "Auto-declaration scanner: Scanned user code for any variable not in the reserved list or pre-declared sets (excluding q1..q32 since they reside in q_vars), declaring them as local floats."

requirements-completed: [MILK-05]

# Metrics
duration: 1.5h
completed: 2026-06-02
---

# Phase 14 Plan 04: D-02 Per-Pixel Fragment Pass Summary

**Implemented the true per-pixel fragment shader pass (D-02) for MilkDrop presets declaring `per_pixel_*` equations. The shader compiles to WGSL, runs once per screen pixel as the first pass of the frame, and writes displacement variables directly to the `q_vars` storage buffer so they are immediately visible to the subsequent warp pass.**

## Accomplishments

- **Per-Pixel AST Transpilation (`transpile_per_pixel`):** Created the transpilation pipeline for converting equation strings into standard GLSL and transpiling via Naga to WGSL.
- **GLSL Visibility Fix:** Equations are inlined directly within `main()`, ensuring the standard pixel coordinates (`x`, `y`, `rad`, `ang`) are in scope.
- **Nested `if` Semicolon Parsing:** Added `rewrite_hlsl_if_calls` and `split_hlsl_if_args` recursive parsers to rewrite statements like `if(cond, a; b, c; d)` to `hlsl_if(cond, (a, b), (c, d))`, which is syntactically valid in GLSL.
- **Auto-Declaration Scanner:** Scans transpiled equations for any custom variables (e.g. `zoomexp`, `thresh`, `dx_r`) and automatically declares them as `float` variables at the top of `main()`, preventing Naga `UnknownVariable` compile errors.
- **Excluding `q1`..`q32`:** Added logic to exclude `q1..q32` from auto-declaration because they are already bound globally inside `q_vars`.
- **Render Pass Integration:** Modified `DynamicEffect` and `MilkDropPipelines` to initialize and run the new per-pixel render pass as the first node in the render graph.
- **Caching (`cached_per_pixel_wgsl`):** Integrated the per-pixel shader caching into `loader.rs` to bypass transpilation on subsequent hot-reload or preset-load cycles.

## Verification Log

| Criterion | Command | Result |
|---|---|---|
| All unit & integration tests pass | `cargo test` | PASS (138/138 tests pass) |
| MilkDrop compilation test | `cargo test test_milk_presets_compilation` | PASS |
| MilkDrop2077 integration tests | `cargo test --test milkdrop_2077` | PASS |
