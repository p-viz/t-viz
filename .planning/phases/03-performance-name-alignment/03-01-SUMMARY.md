---
phase: 03-performance-name-alignment
plan: 01
type: execute
status: completed
subsystem: shaders
tags: [performance, regex, lazy-init, caching]
requires: []
provides: [PERF-01]
affects: [src/shaders/milkdrop.rs, src/shaders/milkdrop_rewriter.rs, src/shaders/transpile.rs, src/shaders/isf.rs, src/shaders/shadertoy.rs, src/shaders/math_engine.rs]
tech-stack:
  added:
    - pattern: "LazyLock<Regex> statics for hot-path regex compilation"
  patterns:
    - "File-level static RE_ declarations with .expect() messages"
key-files:
  created: []
  modified:
    - src/shaders/milkdrop.rs
    - src/shaders/milkdrop_rewriter.rs
    - src/shaders/transpile.rs
    - src/shaders/isf.rs
    - src/shaders/shadertoy.rs
    - src/shaders/math_engine.rs
decisions:
  - "Use LazyLock<Regex> from std::sync for all static-string regex patterns"
  - "Dynamic/parameterized regexes (format!()-based) left as local variables"
  - "Duplicate patterns (RE_ISF/RE_SHADERDATA in isf.rs, RE_UNIFORM_BLOCK in shadertoy.rs) consolidated to one static each"
  - "RE_VAR_LOOKUP in milkdrop.rs for UV variable detection regex"
metrics:
  duration: "~5 minutes"
  completed_date: "2026-05-30"
---

# Phase 03 Performance & Name Alignment — Plan 01: Static Regex Caching

Converted all static-string regex compilation calls across 6 shader transpilation files to `std::sync::LazyLock<Regex>` statics, eliminating redundant regex recompilation on every preset load. Each regex is now compiled exactly once per process lifetime on first access.

## Tasks Completed

| # | Name | Commit | Files |
|---|------|--------|-------|
| 1 | Cache static regexes in milkdrop.rs and milkdrop_rewriter.rs | [5de8a95] | src/shaders/milkdrop.rs (33 statics), src/shaders/milkdrop_rewriter.rs (2 statics) |
| 2 | Cache static regexes in transpile.rs, isf.rs, shadertoy.rs, math_engine.rs | [2a41761] | src/shaders/transpile.rs (8 statics), src/shaders/isf.rs (5 statics), src/shaders/shadertoy.rs (7 statics), src/shaders/math_engine.rs (1 static) |

## Total Regexes Cached: 56 static LazyLock<Regex> declarations

### Breakdown by file
- **milkdrop.rs**: 33 statics — covers version_re, tex2D (1/2/3-arg, shared across if/else branches), integer promotion, type mapping (float1-4, float2x2-4x4), function mapping (lerp, frac, atan2, ddx, ddy, pow, mul), shader_body, sampler declarations, texture-vec2 multiplication, rand_frame, assignment wrappers (mus, base, v, ret), comma pair/triple, texture lookup and UV variable detection
- **milkdrop_rewriter.rs**: 2 statics — RE_HEX, RE_CHAR for \$x and \$' patterns in buffer expressions
- **transpile.rs**: 8 statics — amod swizzle, sampler2D function def, const int, precision, uniform sampler2D iChannel (2 patterns), iChannelBlock, iChannel reference detection
- **isf.rs**: 5 statics — SHADERDATA, ISF JSON block, uniform declarations, varying/in inputs, void main (shared across extract_isf_block and transpile_isf)
- **shadertoy.rs**: 7 statics — mat constructors, vector declarations, swizzle ops, version directive, uniform block (shared across detect_uniform_block and find_uniform_block_span), mainImage, iChannel digit
- **math_engine.rs**: 1 static — RE_VAR for variable name discovery in equation expressions

### Patterns preserved as local (dynamic / format!()-based)
- transpile.rs: `call_re` and `param_ref_re` (lines 228, 264) — function-name parameterized
- transpile.rs: `postprocess_wgsl()` for-loop (lines 324-393) — 60 regexes channel-indexed
- isf.rs: line 301 — `Regex::new(&format!(r"\b{}\b", old_name))` for variable renaming

## Deviations from Plan

None — plan executed exactly as written.

- All LazyLock statics are independent (no circular deps)
- All use `.expect()` with descriptive messages (no `.unwrap()`)
- Dynamic regexes correctly remain as local variables
- `cargo check` passes with zero warnings

## Self-Check: PASSED

| Check | Result |
|-------|--------|
| milkdrop.rs static RE_ count >= 5 | 33 ✓ |
| milkdrop_rewriter.rs static RE_ count == 2 | 2 ✓ |
| transpile.rs static RE_ count >= 3 | 8 ✓ |
| isf.rs static RE_ count >= 2 | 5 ✓ |
| math_engine.rs static RE_ count == 1 | 1 ✓ |
| cargo check zero warnings | PASSED ✓ |
| No static Regex::new().unwrap() in function bodies | PASSED ✓ |
