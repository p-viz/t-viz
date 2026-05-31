# Milestones

## v0.85 Performance Improvements (Shipped: 2026-05-31)

**Phases:** 4 | **Plans:** 10 | **Tasks:** ~8
**Git range:** 65efee2..3b0d7ef (13 commits)

**Delivered:** Eliminated per-frame heap allocations in audio/FFT hot path, implemented dynamic shader cache with zero-I/O preset switching, removed manual resolution/grid flags with auto-scaling, and added async double-buffered GPU readback to eliminate main loop stalls.

**Key accomplishments:**

1. Shader cache: Dynamic capacity (min 15 or 50% of presets), WGSL intermediate caching, zero disk I/O for cached preset switches
2. Zero heap allocations: Stack-allocated samples buffer, borrowed FFT output slices — eliminates per-frame allocations in hot path
3. Auto-scale resolution: Removed `--resolution` and `--grid` flags, terminal-aware render target scaling with aspect ratio preservation
4. Async double-buffered readback: Eliminated main loop stalls from GPU readback, pre-allocated pixel buffer recycling
5. Preset cycling crash fix: Request ID-based callback validation prevents buffer state corruption on rapid preset switching

**Archives:** milestones/v0.85-ROADMAP.md, milestones/v0.85-REQUIREMENTS.md

---

## v0.81 Bug Fixes (Shipped: 2026-05-31)

**Phases:** 3 | **Plans:** 3 | **Tasks:** ~6
**Git range:** d7e3fa5..e9ce0b7

**Delivered:** Fixed playback end handling (single file stops, repeat modes work correctly), seek time alignment (GPU shader time matches audio position), and navigation fixes (previous-track UX with no wrap at index 0).

**Key accomplishments:**

1. Playback end handling: Single file stops at track end, clock halts, app transitions to Paused
2. Repeat modes fixed: Repeat One reloads without infinite loops, Repeat All wraps correctly
3. Seek time alignment: GPU shader elapsed time now matches actual audio position (no visual discontinuity)
4. Navigation fixes: previous_track() single-tap returns current, double-tap goes previous, no wrap at index 0
5. Deadlock prevention: Skipped paused_ack sync on seek when decode thread stopped or track ended
6. Added test_seek_after_track_ended unit test for seek-on-completed-track behavior

**Archives:** milestones/v0.81-ROADMAP.md, milestones/v0.81-REQUIREMENTS.md

---

## v0.8 Debt Cleanup & Multi-Pass

**Shipped:** 2026-05-30
**Phases:** 6 | **Plans:** 19 | **Tasks:** ~50
**Git range:** ccad7a2..615c0f1

**Delivered:** Eliminated 70+ crash-vulnerable unwrap() calls, split 3 monolithic files into 16 focused modules, added 56 static regex caches and FFT single-lock for performance, added 13 audio unit tests (84 total), implemented RenderGraph multi-pass for ShaderToy/ISF/MilkDrop, refreshed all documentation.

**Key accomplishments:**

1. Crash resilience: 70+ unwrap() → ?/expect/poison recovery + TerminalGuard RAII
2. Monolithic file splitting: main.rs, dynamic_effect.rs, math_engine.rs → 16 focused modules
3. Performance wins: 56 LazyLock<Regex>, FFT triple-lock→single-lock, configurable frame limiter
4. Audio test coverage: 13 new unit tests with synthetic WAV fixtures (84 total)
5. RenderGraph multi-pass: DAG-based pipeline for ShaderToy Buffers A-D, ISF, MilkDrop
6. Documentation refreshed: README, DEVELOPMENT.md, COMPATIBILITY.md updated

**Known deferred items at close:** 0 (see STATE.md Deferred Items)

**Archives:** milestones/v0.8-ROADMAP.md, milestones/v0.8-REQUIREMENTS.md
