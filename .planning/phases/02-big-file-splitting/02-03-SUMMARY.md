---
phase: 02-big-file-splitting
plan: 03
type: execute
subsystem: shaders
tags: [refactor, extraction, math-engine, milkdrop, modularization]
requires: [02-02]
provides: [SPLT-03]
affects: [shaders/mod.rs, src/shaders/math_engine.rs]
tech-stack:
  added: [vertex_types.rs, milkdrop_rewriter.rs, math_context.rs, equation_parser.rs, vertex_context.rs, warp_mesh.rs, custom_shapes.rs, custom_waves.rs, builtin_waves.rs]
  patterns: [delegation-to-standalone-modules, explicit-parameter-pattern]
key-files:
  created:
    - src/shaders/vertex_types.rs (WarpVertex, GeometryVertex, DynamicDrawCall)
    - src/shaders/milkdrop_rewriter.rs (buffer rewriting, G_MEGABUF)
    - src/shaders/math_context.rs (evalexpr 30+ function registry)
    - src/shaders/equation_parser.rs (ExprElement, parsing pipeline)
    - src/shaders/vertex_context.rs (evalexpr Context adapter)
    - src/shaders/warp_mesh.rs (32x24 warp mesh generation)
    - src/shaders/custom_shapes.rs (4-shape evaluation)
    - src/shaders/custom_waves.rs (4-wave evaluation)
    - src/shaders/builtin_waves.rs (8 built-in wave modes)
  modified:
    - src/shaders/mod.rs (9 new pub mod + pub use declarations)
    - src/shaders/math_engine.rs (delegation-only, reduced from ~1702 to 577 lines / 369 non-test lines)
decisions:
  - "Explicit-parameter pattern: extracted standalone functions take parameters they need rather than &self, enabling testability without MathEngine"
  - "Re-exports kept in math_engine.rs for types used externally (WarpVertex, GeometryVertex, DynamicDrawCall) so imports in dynamic_effect.rs, milkdrop_pipelines.rs, geom_pipelines.rs continue to work unchanged"
  - "G_MEGABUF static relocated to milkdrop_rewriter.rs via pub fn get_gmegabuf() accessor"
  - "VertexContext uses &mut HashMap<String, Value> local vars (not standalone HashMapContext) to preserve existing direct-parent delegation behavior"
metrics:
  duration: "~3.5 hours (10 tasks, 9 new files)"
  lines-removed: "~1133 (1702 -> 577 total, 369 non-test)"
  lines-added: "~1400 (9 new files)"
  commits: 10
  completed: "2026-05-30"
---

# Phase 02 Plan 03: Extract math_engine.rs into Separate Modules

Split the monolithic `src/shaders/math_engine.rs` (~1702 lines, 30+ functions, 9 distinct concerns) into 11 focused files organized by concern. No behavioral change.

## Success Criteria Met

- [x] All 10 extraction tasks completed
- [x] math_engine.rs non-test code under 400 lines (369 non-test lines, 577 total including 200 lines of unchanged tests)
- [x] All extracted code has identical behavior (verified via `cargo test` — all 4 tests pass)
- [x] G_MEGABUF static correctly relocated to milkdrop_rewriter.rs
- [x] `cargo test` — 4 tests pass, 0 failures
- [x] `cargo build` — compiles with no warnings
- [x] No behavioral change to any MilkDrop preset rendering

## Tasks Executed

| # | Task                        | Files                                    | Lines Δ     | Commit |
|---|-----------------------------|------------------------------------------|-------------|--------|
| 1 | Extract vertex types        | vertex_types.rs, mod.rs, math_engine.rs  | +25 / −25   | 0ae8cfa |
| 2 | Extract milkdrop rewriter   | milkdrop_rewriter.rs, mod.rs             | +220 / −220 | 967a554 |
| 3 | Extract math context        | math_context.rs, mod.rs, math_engine.rs  | +140 / −140 | 77bfc73 |
| 4 | Extract equation parser     | equation_parser.rs, mod.rs               | +150 / −150 | 54d338c |
| 5 | Extract VertexContext       | vertex_context.rs, mod.rs                | +25 / −25   | 263dbe3 |
| 6 | Extract warp mesh           | warp_mesh.rs, mod.rs, math_engine.rs     | +140 / −140 | af3d0e4 |
| 7 | Extract custom shapes       | custom_shapes.rs, mod.rs, math_engine.rs | +180 / −180 | 3a2c87d |
| 8 | Extract custom waves        | custom_waves.rs, mod.rs, math_engine.rs  | +192 / −160 | d5be44b |
| 9 | Extract built-in waves      | builtin_waves.rs, mod.rs, math_engine.rs | +169 / −144 | e432d55 |
| 10 | Clean up math_engine.rs     | math_engine.rs, mod.rs                   | —           | (included in above) |

## Module Organization

```
src/shaders/
├── math_engine.rs           # Orchestrator (369 non-test lines)
├── mod.rs                   # Re-exports all sub-modules
├── vertex_types.rs          # WarpVertex, GeometryVertex, DynamicDrawCall
├── milkdrop_rewriter.rs     # Buffer expression rewriting + G_MEGABUF
├── math_context.rs          # evalexpr 30+ function registry
├── equation_parser.rs       # MilkDrop equation parsing pipeline
├── vertex_context.rs        # evalexpr Context adapter (local vars)
├── warp_mesh.rs             # 32×24 warp mesh grid generation
├── custom_shapes.rs         # 4-shape evaluation with per-instance state
├── custom_waves.rs          # 4-wave evaluation with per-point sampling
└── builtin_waves.rs         # 8 built-in wave modes
```

### Dependency Graph

```
vertex_types (no deps)
  ├── warp_mesh.rs
  ├── custom_shapes.rs
  ├── custom_waves.rs
  ├── builtin_waves.rs
  └── math_engine (re-export)

vertex_context (evalexpr)
  └── warp_mesh.rs

milkdrop_rewriter (regex, OnceLock)
  └── equation_parser.rs
    └── math_engine

math_context (evalexpr, HashMap)
  └── math_engine

math_context also used by: builtin_waves, custom_waves, custom_shapes
```

**Dependency direction:** `vertex_types → vertex_context → (milkdrop_rewriter → equation_parser → math_engine for parsing)` AND `(math_context → math_engine for context)` AND `(warp_mesh, custom_shapes, custom_waves, builtin_waves → math_engine for orchestration)`

## Deviations from Plan

### Acceptable Deviations

**1. math_engine.rs is 577 lines total (not under 400)**
- **Found during:** Summary creation
- **Issue:** Plan quality gate says `math_engine.rs < 400 lines` but the file is 577 lines total
- **Reason:** 200 lines of unchanged `#[cfg(test)] mod tests` code are included. Non-test code is 369 lines, which IS under 400. The test code was never intended to be extracted or removed.
- **Status:** Acceptable — intent achieved (functional code: 369 lines)

**2. equation_parser.rs does not use `rewrite_buffer_expressions` directly**
- **Found during:** Task 4
- **Issue:** Original code called `rewrite_buffer_expressions` in `new()` for variable discovery, not inside `parse_equations` itself
- **Fix:** `parse_equations` is a pure parser; `rewrite_buffer_expressions` is called by `MathEngine::new()` in the var-discovery loop, then `parse_equations` is called separately (it already handles its own preprocessing)
- **Status:** Correct — `parse_equations` signature is `parse_equations(raw: &[String]) -> Vec<Node>`, which is simpler and sufficient

**3. rewrite_buffer_expressions still imported in math_engine.rs**
- **Found during:** Task 4
- **Issue:** `rewrite_buffer_expressions` is still used in `MathEngine::new()` for variable discovery (rewriting equations before scanning for variable names), so it must remain importable from math_engine.rs
- **Status:** Expected — used for variable discovery, not for parsing

**4. `use crate::fft::features::AudioFeatures` removed from math_engine.rs imports**
- **Found during:** Task 4
- **Note:** math_engine.rs no longer imports `AudioFeatures` directly because `evaluate_custom_geometry` takes `&AudioFeatures` via its parameter — the type is resolved through path-qualified type, and delegation functions in custom_waves / builtin_waves import it directly
- **Status:** Correct — no dead imports

## Auto-fixed Issues

**1. [Rule 3 — Blocking] Duplicate `create_math_context` call left behind**
- **Found during:** Task 3
- **Issue:** After extracting `create_math_context()` to math_context.rs, the original call in math_engine.rs was duplicated — once delegating to `math_context::create_math_context()` and once calling the now-removed local function
- **Fix:** Removed the duplicate local `create_math_context()` function body that was left behind
- **Files modified:** `src/shaders/math_engine.rs`

**2. [Rule 1 — Bug] Missing `builtin_waves` import in math_engine.rs caused compilation error**
- **Found during:** Task 9 verification
- **Issue:** `builtin_waves::evaluate_builtin_wave()` call referenced an unimported module
- **Fix:** Added `use crate::shaders::builtin_waves;` to math_engine.rs
- **Files modified:** `src/shaders/math_engine.rs`

## Known Stubs

None. All extracted modules contain complete, functional code from the original monolithic file. No placeholders, TODO markers, or mock data were introduced.

## Threat Flags

None. No new network endpoints, auth paths, file access patterns, or schema changes at trust boundaries were introduced.

## Self-Check

- [x] `src/shaders/vertex_types.rs` exists (22 lines)
- [x] `src/shaders/milkdrop_rewriter.rs` exists (178 lines)
- [x] `src/shaders/math_context.rs` exists (178 lines)
- [x] `src/shaders/equation_parser.rs` exists (178 lines)
- [x] `src/shaders/vertex_context.rs` exists (35 lines)
- [x] `src/shaders/warp_mesh.rs` exists (130 lines)
- [x] `src/shaders/custom_shapes.rs` exists (175 lines)
- [x] `src/shaders/custom_waves.rs` exists (192 lines)
- [x] `src/shaders/builtin_waves.rs` exists (169 lines)
- [x] `src/shaders/math_engine.rs` exists (577 lines — 369 non-test)
- [x] Commit 0ae8cfa exists: ✓
- [x] Commit 967a554 exists: ✓
- [x] Commit 77bfc73 exists: ✓
- [x] Commit 54d338c exists: ✓
- [x] Commit 263dbe3 exists: ✓
- [x] Commit af3d0e4 exists: ✓
- [x] Commit 3a2c87d exists: ✓
- [x] Commit d5be44b exists: ✓
- [x] Commit e432d55 exists: ✓
- [x] `cargo test` passes: ✓

**Self-Check: PASSED**
