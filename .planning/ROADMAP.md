# Roadmap: t-viz

## Overview

Clean up critical safety debt in the audio visualizer's error handling and build system, split monolithic files for maintainability, fix performance issues (regex caching, frame limiter, FFT locking), add audio unit tests, apply debt fixes to built-in effects, add multi-pass ShaderToy/ISF rendering, then update all documentation. 6 phases ordered from highest-risk (panic safety) to final polish (docs).

## MVPs

This project uses MVP-mode phases — each phase delivers a complete vertical slice of the project.

| Phase | MVP Delivers | Mode |
|-------|-------------|------|
| 1 | Application no longer panics on error in critical paths, terminal restored on crash | mvp |
| 2 | Monolithic files split into maintainable modules without behavior changes | mvp |
| 3 | GPU-bound frame time improved, frame limiter honors user config, name is consistent | mvp |
| 4 | Audio core has unit tests; built-in effects are debt-free | mvp |
| 5 | ShaderToy Buffers A-D + ISF multi-pass rendering via MilkDrop pipeline | mvp |
| 6 | All docs reflect current feature set and workflow | mvp |

## Phases

| 5 | ShaderToy Buffers A-D + ISF multi-pass rendering via MilkDrop pipeline | mvp |
| 6 | All docs reflect current feature set and workflow | mvp |

## Phases

- [x] **Phase 1: Critical Safety & Build Fix** — Replace unwrap() with ? in critical paths, fix mutex poisoning, add panic guard, fix build.rs (completed 2026-05-30)
- [x] **Phase 2: Big File Splitting** — Split main.rs, dynamic_effect.rs, math_engine.rs into focused modules
 (completed 2026-05-30)
- [x] **Phase 3: Performance & Name Alignment** — Regex OnceLock caching, FFT lock once, frame limiter respects --refresh-rate, name alignment, deferred unwrap audit
 (completed 2026-05-30)
- [x] **Phase 4: Audio Tests & Built-in Cleanup** — Unit tests for audio core + debt fixes to Equaliser/Spectrogram/Glitch (completed 2026-05-30)
- [x] **Phase 5: Multi-Pass Features** — ShaderToy JSON Buffers A-D + ISF multi-pass rendering via MilkDrop pipeline (completed 2026-05-30)
- [ ] **Phase 6: Documentation** — Update README, DEVELOPMENT.md, COMPATIBILITY.md

## Phase Details

### Phase 1: Critical Safety & Build Fix

**Goal**: Application handles errors gracefully in critical paths, terminal is always restored on crash, and builds are deterministic
**Depends on**: Nothing (first phase)
**Mode**: mvp
**Requirements**: SAFE-01, SAFE-02, SAFE-03, SAFE-04, SAFE-05, CFG-01
**Success Criteria** (what must be TRUE):

  1. Application builds successfully with build.rs using CARGO_MANIFEST_DIR — no fragile parent-path chain panics
  2. All unwrap() calls in main.rs (18+), gpu.rs (6+), and hot_reload.rs (5+) are replaced with ? propagation — no panics from normal error scenarios
  3. All mutex lock().unwrap() patterns have poison recovery (.unwrap_or_else(|e| e.into_inner())) — poisoned mutexes don't cascade into panics
  4. A catch_unwind guard wraps the main loop — if a panic occurs, terminal alternate screen is restored and raw mode disabled
  5. No regressions in existing audio playback, visualization, or keyboard controls

**Risks**: Mutex poison recovery may mask bugs if overused; catch_unwind cannot catch all panics (e.g., abort on OOM)
**Plans**: 2 plans

Plans:
**Wave 1**

- [x] 01-01-PLAN.md — Crash resilience: build.rs path determinism, gpu.rs poison recovery, hot_reload.rs last_err fix

**Wave 2** *(blocked on Wave 1 completion)*

- [x] 01-02-PLAN.md — Terminal safety: main.rs poison recovery, TerminalGuard RAII, catch_unwind guard

### Phase 2: Big File Splitting

**Goal**: Monolithic source files are split into manageable modules without any behavioral change
**Depends on**: Phase 1
**Mode**: mvp
**Requirements**: SPLT-01, SPLT-02, SPLT-03
**Success Criteria** (what must be TRUE):

  1. main.rs (~1084 lines) is split — main loop orchestration extracted into dedicated `orchestrator.rs` module; main.rs drops below 500 lines
  2. dynamic_effect.rs (~1231 lines) is split — pipeline creation and bind group helpers extracted into separate files; main file drops below 500 lines
  3. math_engine.rs (~1702 lines) is split — per-pass expression evaluator modules extracted; main file drops below 600 lines
  4. All existing visual effects (built-in + ShaderToy + ISF + MilkDrop) render identically before and after the split — no regressions
  5. `cargo test` passes and the binary compiles without warnings

**Risks**: Rust module visibility issues during extraction may require temporary `pub(crate)` adjustments; git blame history lost on moved code
**Plans**: 3 plans

Plans:
**Wave 1**

- [x] 02-01-PLAN.md — Split main.rs (~1102→~350 lines): extract audio scanning, CLI config, TerminalGuard, and main loop orchestration into focused modules
- [x] 02-02-PLAN.md — Split dynamic_effect.rs (~1231→~660 lines): extract ISF uniforms, bind groups, geometry pipelines, MilkDrop multi-pass pipelines
- [x] 02-03-PLAN.md — Split math_engine.rs (~1702→~577 lines, 369 non-test): extract rewriter, math context factory, equation parser, vertex types, warp mesh, custom shapes/waves, built-in waves

### Phase 3: Performance & Name Alignment

**Goal**: Application runs at user-configured refresh rate without redundant computation, name is consistent everywhere
**Depends on**: Phase 2
**Mode**: mvp
**Requirements**: PERF-01, PERF-02, CFG-02, CFG-03, SAFE-06
**Success Criteria** (what must be TRUE):

  1. Regex compilation happens once via OnceLock/LazyLock statics in milkdrop.rs, transpile.rs, isf.rs, shadertoy.rs — no recompilation per preset load or per frame
  2. FFT buffer is locked once per frame instead of triple-locking — measurable frame time reduction in profiler output
  3. Frame limiter respects the --refresh-rate CLI argument (user can set 10, 30, 60, etc.) instead of hardcoded 60fps
  4. All code, CLI help text, error messages, module docs, and internal references use the canonical name "t-viz" consistently
  5. Non-critical modules (dynamic_effect, vis/*, audio/*, shaders/*) have unwrap() instances audited and resolved with ?/match

**Risks**: OnceLock initialization order could introduce subtle bugs if statics are accessed before init; SAFE-06 audit may be broad — defer if too large
**Plans**: 3 plans

Plans:
**Wave 1**
- [x] 03-01-PLAN.md — Regex LazyLock caching across 6 shader files (PERF-01)
- [x] 03-02-PLAN.md — FFT single-lock + frame limiter respects --refresh-rate (PERF-02, CFG-02)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 03-03-PLAN.md — Unwrap audit in vis/*, audio/*, shaders/* + name alignment (SAFE-06, CFG-03)

### Phase 4: Audio Tests & Built-in Cleanup

**Goal**: Audio core modules have unit test coverage, built-in effects are debt-free without behavior changes
**Depends on**: Phase 2
**Mode**: mvp
**Requirements**: TEST-01, TEST-02, TEST-03, BLTN-01, BLTN-02, BLTN-03
**Success Criteria** (what must be TRUE):

  1. Unit tests cover the audio player decode loop and resampler initialization — all pass under `cargo test`
  2. Unit tests cover AudioLoader file probing and format detection for MP3, FLAC, WAV, OGG — all pass under `cargo test`
  3. Unit tests cover SeekTarget logic (seek forward, backward, by percentage, by time) — all pass under `cargo test`
  4. Equaliser Bars effect compiles and renders identically after unwrap→? fixes (no behavior change, verified by before/after screenshots or visual comparison)
  5. Spectrogram and Glitch effects compile and render identically after unwrap→? fixes (no behavior change)

**Risks**: Audio tests may need real audio files or mocks; visual comparison of effects is subjective — document "no regression" by functional check
**Plans**: 3 plans

Plans:
**Wave 1**
- [x] 04-01-PLAN.md — Player poison recovery (4 lock().unwrap() → poison recovery) + BLTN-01/02/03 verification
- [x] 04-02-PLAN.md — SeekTarget unit tests + AudioLoader format detection tests (synthetic WAV)
**Wave 2** *(blocked on Wave 1 completion)*
- [x] 04-03-PLAN.md — AudioPlayer resampler init, construction, and play-behavior tests

### Phase 5: Multi-Pass Features

**Goal**: ShaderToy JSON and ISF presets fully utilize multi-pass rendering (Buffers A-D and ISF multi-pass) via the existing MilkDrop pipeline
**Depends on**: Phase 4
**Mode**: mvp
**Requirements**: FEAT-01, FEAT-02
**Success Criteria** (what must be TRUE):

  1. ShaderToy JSON presets that define multiple render passes (Buffers A, B, C, D) render each buffer correctly through the MilkDrop multi-pass pipeline — image output matches ShaderToy reference
  2. ISF presets with multi-pass support render correctly through the MilkDrop pipeline — image output matches ISF reference renderer
  3. Existing single-buffer ShaderToy presets continue to render identically — no regression
  4. Existing single-pass ISF presets continue to render identically — no regression
  5. Multi-pass pipeline performance is acceptable (no worse than 2x single-pass frame time)

**Risks**: ShaderToy JSON buffer semantics (feedback, resolution inheritance) may not map 1:1 to MilkDrop pipeline; pipeline compatibility may require shader uniform mapping adjustments
**Plans**: 5 plans

Plans:
**Wave 1**
- [x] 05-01-PLAN.md — RenderGraph core: DAG structures, resource allocations, topological sorting (FEAT-01/02 base) (completed 2026-05-30)

**Wave 2** *(blocked on Wave 1)*
- [x] 05-02-PLAN.md — Framework integration: refactor built-in effects and GpuRenderer to run via RenderGraph (completed 2026-05-30)

**Wave 3** *(blocked on Wave 2)*
- [x] 05-03-PLAN.md — ShaderToy multi-pass (FEAT-01): loading, transpilation, feedback ping-ponging (completed 2026-05-30)
- [x] 05-04-PLAN.md — ISF multi-pass (FEAT-02): loading, transpilation, multi-pass graph (completed 2026-05-30)
- [x] 05-05-PLAN.md — MilkDrop integration: port custom geom and warp pipelines to RenderGraph nodes (completed 2026-05-30)

### Phase 6: Documentation

**Goal**: All documentation files accurately reflect the current state of the project after all refactors and features
**Depends on**: Phase 5
**Mode**: mvp
**Requirements**: DOCS-01, DOCS-02, DOCS-03
**Success Criteria** (what must be TRUE):

  1. README.md accurately describes current feature set: all built-in effects, preset format support (ShaderToy/ISF/MilkDrop), CLI flags, and platform requirements
  2. DEVELOPMENT.md documents the current build, test, and shader hot-reload workflow along with project structure reflecting the split modules
  3. COMPATIBILITY.md lists current transpilation support for ShaderToy, ISF, and MilkDrop formats with known limitations per format
  4. All code references, CLI usage examples, and paths in docs match the actual codebase

**Risks**: Docs may drift again if future changes aren't documented; low risk for final pass
**Plans**: 3 plans

Plans:
**Wave 1**

- [x] 06-01-PLAN.md — README.md update (DOCS-01): fix typos, update effect count, add CLI reference, document multi-pass
- [x] 06-02-PLAN.md — DEVELOPMENT.md update (DOCS-02): update project structure, add preset formats, document --dev-mode
- [x] 06-03-PLAN.md — COMPATIBILITY.md update (DOCS-03): rewrite ShaderToy JSON multi-pass section, add Phase 5 notes

## Progress

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Critical Safety & Build Fix | 2/2 | Complete | 2026-05-30 |
| 2. Big File Splitting | 3/3 | Complete | 2026-05-30 |
| 3. Performance & Name Alignment | 3/3 | Complete | 2026-05-30 |
| 4. Audio Tests & Built-in Cleanup | 3/3 | Complete | 2026-05-30 |
| 5. Multi-Pass Features | 5/5 | Complete | 2026-05-30 |
| 6. Documentation | 3/3 | Complete | 2026-05-30 |
