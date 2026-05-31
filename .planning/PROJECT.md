# t-viz

## What This Is

GPU-accelerated terminal audio visualizer with multi-pass rendering. Plays local audio files (MP3, FLAC, WAV, OGG) and renders real-time GPU shader effects in the terminal. Supports 5 preset formats: native WGSL, ShaderToy GLSL, ShaderToy JSON (multi-pass Buffers A-D), ISF (multi-pass), and MilkDrop (.milk with 4-pass pipeline) alongside 3 built-in visualizations.

## Core Value

Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.

## Current Milestone: v0.81 Bug Fixes — SHIPPED 2026-05-31

**Goal:** Fix audio playback end handling, seek time alignment, and previous-track navigation UX.

**Goal achieved:** All 6 requirements validated. Playback stops correctly at track end, repeat modes work, seek aligns GPU shader time, navigation edge cases fixed.

## Current Milestone: v0.85 Performance Improvements — SHIPPED 2026-05-31

**Goal:** Eliminate 4 identified performance bottlenecks: GPU readback stalls, wasteful full-resolution rendering, per-frame allocations in audio/FFT processing, and repeated shader file I/O on preset switches.

**Goal achieved:** All 10 requirements validated. Shader cache with dynamic capacity (min 15), zero-alloc audio/FFT hot path, auto-scale resolution, async double-buffered readback.

## Requirements

### Validated

- ✓ Audio playback with symphonia + cpal (MP3, FLAC, WAV, OGG) — existing
- ✓ Real-time FFT analysis (4096-point, 512 EQ bins) — existing
- ✓ Beat detection (energy-based onset) — existing
- ✓ WGSL built-in effects: Equaliser Bars, Spectrogram, Glitch — existing
- ✓ ShaderToy GLSL preset loading and transpilation to WGSL — existing
- ✓ ISF preset loading and transpilation — existing
- ✓ MilkDrop .milk preset loading with multi-pass rendering pipeline — existing
- ✓ Terminal character grid rendering with Unicode glyphs and color quantization — existing
- ✓ Keyboard controls (play/pause, seek, shuffle, repeat, preset switching, quit) — existing
- ✓ Hot-reload shader development workflow — existing
- ✓ Crossfade between presets — existing
- ✓ Audio texture binding for shader iChannels — existing
- ✓ CLI argument parsing (gain, resolution, grid, preset, refresh-rate, etc.) — existing
- ✓ Replace unwrap() with ? propagation / match throughout codebase — v0.8
- ✓ Fix mutex poisoning patterns with poison recovery — v0.8
- ✓ Moderate splitting of monolithic files (>500 lines each) — v0.8
- ✓ Fix build.rs parent-path chain fragility — v0.8
- ✓ Move regex compilation to OnceLock/LazyLock statics — v0.8
- ✓ Fix redundant FFT buffer triple-locking per frame — v0.8
- ✓ Add unit tests for audio engine/player/seek core logic — v0.8
- ✓ Fix 60fps frame limiter to respect --refresh-rate CLI arg — v0.8
- ✓ Fix terminal not restored on panic outside catch_unwind — v0.8
- ✓ Clean up built-in effects (apply debt fixes, no behavior change) — v0.8
- ✓ Align docs / code to canonical name "t-viz" — v0.8
- ✓ Full multi-pass for ShaderToy JSON presets (Buffers A-D) — v0.8
- ✓ ISF multi-pass support via RenderGraph pipeline — v0.8
- ✓ Update README, DEVELOPMENT.md, COMPATIBILITY.md — v0.8
- ✓ Single file playback stops correctly at track end — v0.81
- ✓ Repeat One mode correctly reloads without infinite loops — v0.81
- ✓ Repeat All mode correctly wraps to first track — v0.81
- ✓ Seek operation aligns GPU shader elapsed time with audio position — v0.81
- ✓ previous_track() single-tap returns current, double-tap goes previous — v0.81
- ✓ Double-tap at index 0 stays at index 0 (no wrap) — v0.81
- ✓ Shader cache: dynamic capacity (min 15 or 50% of presets) — v0.85
- ✓ WGSL intermediate caching skips Naga transpilation on unchanged source — v0.85
- ✓ Zero disk I/O for cached preset switches — v0.85
- ✓ Stack-allocated samples buffer, borrowed FFT output — v0.85
- ✓ Numerically identical EQ bin values after pre-allocation — v0.85
- ✓ Auto-scale resolution: `--resolution` and `--grid` flags removed — v0.85
- ✓ Aspect ratio preserved via cell aspect ratio scaling — v0.85
- ✓ Visually correct output after resolution scaling change — v0.85
- ✓ Async double-buffered GPU readback eliminates main loop stalls — v0.85
- ✓ Correct visual output with stale-frame handling — v0.85

### Active

- [ ] Visual feedback when track ends — low priority, cosmetic
- [ ] Resume playback from seek position in shader — deferred, minor UX improvement

### Out of Scope

- Configurable preset cache size — deferred, low user impact
- Global gmegabuf isolation — deferred, low risk for local-only app
- New built-in visual effects — scope was cleanup, not features
- wgpu version upgrade — stay pinned to 22 for stability
- main.rs main loop extraction — architectural debt, deferred from SPLT-01
- Previous track single-tap behavior change — current double-tap UX is intentional design
- GPU compute shader for EQ processing — too complex, CPU heap-allocation removal sufficient
- Expression complexity limits for MilkDrop presets — security concern, deferred
- Shader file size limits — security concern, deferred
- Global gmegabuf isolation per preset — security concern, deferred

## Context

Shipped v0.8 with ~14,000 LOC Rust across 60 source files in 9 modules. Shipped v0.81 with 6 bug fixes across 3 phases (+127/-35 lines in 5 files). Shipped v0.85 with 4 performance phases: +621/-240 lines in 12 source files across 13 commits in 1 day.

Tech stack: Rust 2024, wgpu 22, naga 22, symphonia, cpal, rubato, rustfft, crossterm, clap.
RenderGraph DAG-based multi-pass pipeline handles ShaderToy, ISF, and MilkDrop presets.
56 static LazyLock<Regex> patterns for zero-recompilation shader transpilation.
84+ unit tests passing (including 14 audio core tests with synthetic WAV fixtures).

## Constraints

- **Language**: Rust edition 2024 — entire application
- **GPU**: wgpu 22 (pinned) — Vulkan 1.1+ / DirectX 12
- **Threading**: Single-threaded main loop with one background decode thread
- **Target**: Cross-platform desktop (Windows, Linux, macOS)
- **Output**: Terminal-only via crossterm (no GUI)

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Debt-first ordering | Stability and maintainability before feature expansion | ✓ Good — no crashes during feature work |
| Moderate file splitting | Extract obvious modules without over-engineering | ✓ Good — 16 new focused modules |
| All CONCERNS.md items in scope | Comprehensive cleanup pass | ✓ Good — 27/27 requirements complete |
| Docs last | Avoid rewriting docs that would change during refactors | ✓ Good — accurate final state |
| Presets stay gitignored | Keep current behavior, no change | ✓ Good — no disruption |
| LazyLock<Regex> statics | Compiled once per process lifetime | ✓ Good — eliminated regex recompilation |
| Single MutexGuard scope for FFT | Lock once per frame, drop before GPU work | ✓ Good — reduced contention |
| Configurable frame limiter | 1_000_000 / refresh_rate, clamped 10-60 | ✓ Good — user control over FPS |
| RenderGraph for multi-pass | Unified DAG pipeline for all formats | ✓ Good — ShaderToy, ISF, MilkDrop unified |
| expect() message convention | field_name: set in init() format | ✓ Good — immediate identification |
| Mutex poison recovery pattern | .unwrap_or_else(\|e\| e.into_inner()) | ✓ Good — consistent across all modules |
| main.rs not fully split | Main loop too coupled to extract safely | ⚠️ Revisit — still 902 lines |
| Return Duration from seek | Enables shader time alignment | ✓ Good — eliminates visual discontinuity |
| Populate single-file playlist | Unify behavior across playlist and single-file modes | ✓ Good — consistent playback |
| AppState::Paused on loader failure | Prevents infinite play attempts on bad files | ✓ Good — user sees stable state |
| Dynamic cache min 15 or 50% of presets | Scales with preset library size | ✓ Good — handles small and large collections |
| WGSL intermediate caching | Skip Naga transpilation when source unchanged | ✓ Good — significant latency reduction |
| Stack-allocated samples buffer | Eliminates per-frame heap allocation | ✓ Good — zero alloc in hot path |
| Borrowed FFT output slices | Avoid cloning Complex<f32> vector per frame | ✓ Good — zero alloc in hot path |
| Remove --resolution and --grid flags | Auto-detection is simpler for users | ✓ Good — no manual tuning needed |
| Double-buffered async readback | Simpler than background thread | ✓ Good — no stalls, no extra thread |
| Request ID validation for GPU mapping | Prevents buffer state corruption on rapid preset switch | ✓ Good — fixes crash on fast cycling |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd-complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---

*Last updated: 2026-05-31 after v0.85 milestone completion*
