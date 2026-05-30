# t-viz

## What This Is

GPU-accelerated terminal audio visualizer. Plays local audio files (MP3, FLAC, WAV, OGG) and renders real-time GPU shader effects in the terminal. Supports ShaderToy GLSL, ISF, and MilkDrop preset formats alongside built-in visualizations.

## Core Value

Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.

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

### Active

- [ ] **DEBT-01**: Replace unwrap() with ? propagation / match throughout codebase
- [ ] **DEBT-02**: Fix mutex poisoning patterns (lock().unwrap()) with poison recovery
- [ ] **DEBT-03**: Moderate splitting of monolithic files (>500 lines each)
- [ ] **DEBT-04**: Fix build.rs parent-path chain fragility
- [ ] **DEBT-05**: Move regex compilation to OnceLock/LazyLock statics
- [ ] **DEBT-06**: Fix redundant FFT buffer triple-locking per frame
- [ ] **DEBT-07**: Add unit tests for audio engine/player/seek core logic
- [ ] **DEBT-08**: Fix 60fps frame limiter to respect --refresh-rate CLI arg
- [ ] **DEBT-09**: Fix terminal not restored on panic outside catch_unwind
- [ ] **DEBT-10**: Clean up built-in effects (apply debt fixes, no behavior change)
- [ ] **DEBT-11**: Align docs / code to canonical name "t-viz"
- [ ] **FEAT-01**: Full multi-pass for ShaderToy JSON presets (Buffers A-D)
- [ ] **FEAT-02**: ISF multi-pass support using MilkDrop pipeline
- [ ] **DOCS-01**: Update README, DEVELOPMENT.md, COMPATIBILITY.md

### Out of Scope

- Configurable preset cache size — deferred, low user impact
- Async GPU readback — deferred, too complex for current milestone
- Global gmegabuf isolation — deferred, low risk for local-only app
- Render resolution auto-scaling — deferred, minor optimization
- New built-in visual effects — scope is cleanup, not new features
- wgpu version upgrade — stay pinned to 22 for stability

## Context

t-viz started as a GLSL-only ShaderToy viewer, then expanded to support MilkDrop .milk presets. The MilkDrop implementation added a multi-pass rendering pipeline, CPU-side math expression evaluator (MathEngine), and HLSL-to-GLSL translator. These additions happened rapidly, creating technical debt: excessive unwrap(), monolithic files, redundant regex compilation, mutex patterns without poison recovery, and untested audio core. Docs fell out of sync.

The codebase is a single binary with ~7 modules (audio, config, controls, engine, fft, renderer, shaders, transport, vis). Architecture is main-loop orchestration with layered module decomposition.

## Constraints

- **Language**: Rust edition 2024 — entire application
- **GPU**: wgpu 22 (pinned) — Vulkan 1.1+ / DirectX 12
- **Threading**: Single-threaded main loop with one background decode thread
- **Target**: Cross-platform desktop (Windows, Linux, macOS)
- **Output**: Terminal-only via crossterm (no GUI)

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Debt-first ordering | Stability and maintainability before feature expansion | — Pending |
| Moderate file splitting | Extract obvious modules without over-engineering | — Pending |
| All CONCERNS.md items in scope | Comprehensive cleanup pass | — Pending |
| Docs last | Avoid rewriting docs that would change during refactors | — Pending |
| Presets stay gitignored | Keep current behavior, no change | — Pending |

---

*Last updated: 2026-05-29 after initialization*
