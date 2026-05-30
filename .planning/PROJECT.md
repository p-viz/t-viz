# t-viz

## What This Is

GPU-accelerated terminal audio visualizer with multi-pass rendering. Plays local audio files (MP3, FLAC, WAV, OGG) and renders real-time GPU shader effects in the terminal. Supports 5 preset formats: native WGSL, ShaderToy GLSL, ShaderToy JSON (multi-pass Buffers A-D), ISF (multi-pass), and MilkDrop (.milk with 4-pass pipeline) alongside 3 built-in visualizations.

## Core Value

Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.

## Current Milestone: v0.81 Bug Fixes

**Goal:** Fix audio playback end handling, seek time alignment, and previous-track navigation UX.

**Target features:**
- Single file playback stops correctly at track end
- Repeat One/All modes work correctly with single and multi-file playlists
- Seek operation aligns GPU shader time with audio position
- Previous track navigation: single-tap returns current, double-tap goes previous, no wrap at index 0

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

### Active

- [ ] **PLAY-01**: Single audio file playback stops correctly at track end — clock halts, app state transitions to Paused when repeat is Off
- [ ] **PLAY-02**: Repeat One mode correctly reloads and restarts a single track without infinite reload loops
- [ ] **PLAY-03**: Repeat All mode correctly wraps to first track after last track ends
- [ ] **SEEK-01**: Seek operation aligns GPU shader elapsed time with actual audio position (no visual discontinuity)
- [ ] **NAV-01**: `previous_track()` single-tap returns current track; double-tap goes to previous track
- [ ] **NAV-02**: When at index 0, double-tap stays at index 0 (no wrap-around to last track)

### Out of Scope

- Configurable preset cache size — deferred, low user impact
- Async GPU readback — deferred, too complex for current milestone
- Global gmegabuf isolation — deferred, low risk for local-only app
- Render resolution auto-scaling — deferred, minor optimization
- New built-in visual effects — scope was cleanup, not new features
- wgpu version upgrade — stay pinned to 22 for stability
- main.rs main loop extraction — architectural debt, deferred from SPLT-01

### Out of Scope

- Configurable preset cache size — deferred, low user impact
- Async GPU readback — deferred, too complex for current milestone
- Global gmegabuf isolation — deferred, low risk for local-only app
- Render resolution auto-scaling — deferred, minor optimization
- New built-in visual effects — scope was cleanup, not new features
- wgpu version upgrade — stay pinned to 22 for stability
- main.rs main loop extraction — architectural debt, deferred from SPLT-01

## Context

Shipped v0.8 with ~14,000 LOC Rust across 60 source files in 9 modules.
Tech stack: Rust 2024, wgpu 22, naga 22, symphonia, cpal, rubato, rustfft, crossterm, clap.
RenderGraph DAG-based multi-pass pipeline handles ShaderToy, ISF, and MilkDrop presets.
56 static LazyLock<Regex> patterns for zero-recompilation shader transpilation.
84 unit tests passing (including 13 audio core tests with synthetic WAV fixtures).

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

*Last updated: 2026-05-31 after v0.81 milestone started*
