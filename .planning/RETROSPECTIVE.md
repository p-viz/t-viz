# Project Retrospective

*A living document updated after each milestone. Lessons feed forward into future planning.*

## Milestone: v0.8 — Debt Cleanup & Multi-Pass

**Shipped:** 2026-05-30
**Phases:** 6 | **Plans:** 19 | **Sessions:** 1

### What Was Built
- Crash resilience: 70+ unwrap() → ?/expect/poison recovery + TerminalGuard RAII
- File splitting: 3 monolithic files → 16 focused modules (math_engine 1702→577 lines)
- Performance: 56 LazyLock<Regex> statics, FFT single-lock, configurable frame limiter
- Audio test coverage: 13 new unit tests with synthetic WAV fixtures (84 total)
- RenderGraph multi-pass: DAG-based pipeline for ShaderToy Buffers A-D, ISF, MilkDrop
- Documentation: README, DEVELOPMENT.md, COMPATIBILITY.md refreshed

### What Worked
- Debt-first ordering (safety → splitting → perf → tests → features → docs) prevented regressions during feature work
- Atomic commits per task made debugging and rollback trivial
- Pub mod + pub use re-export pattern preserved backward compatibility during splitting
- TDD for audio tests (RED phase sufficient when testing existing behavior)
- Synthetic WAV fixtures eliminated external audio file dependencies

### What Was Inefficient
- math_engine.rs split took 3.5h (10 tasks, 9 new files) — most complex extraction
- main.rs target of <500 lines unrealistic (main loop too coupled to extract safely)
- ISF dual-metadata bug discovered during Phase 5 (shadertoy_metadata not cleared on ISF presets) — could have been caught earlier

### Patterns Established
- expect() message format: "field_name: set in init()" for Option<wgpu::Resource> invariants
- Mutex poison recovery: .lock().unwrap_or_else(|e| e.into_inner()) — canonical for all production locks
- LazyLock<Regex> statics with .expect() messages for shader transpilation
- RenderGraph node pattern: Option<Pipeline> + Option<BindGroup> for testability without live Device
- Synthetic test fixtures: write_test_wav() pattern for audio module isolation

### Key Lessons
1. Split files BEFORE adding features — the splitting phase created modules that the feature phase cleanly extended
2. Plan line-count targets should account for inline test code (math_engine 200 lines of tests kept the file above target)
3. RenderGraph as a unified abstraction for all multi-pass formats was simpler than separate per-format pipelines
4. Deferred unwrap audit (SAFE-06) correctly clustered with Phase 3 perf work — same files, same patterns

### Cost Observations
- Model mix: single model used throughout
- Sessions: 1 (continuous)
- Notable: 19 plans in ~7 hours — debt cleanup + feature work in a single day

---

## Milestone: v0.85 — Performance Improvements

**Shipped:** 2026-05-31
**Phases:** 4 | **Plans:** 10 | **Sessions:** 1

### What Was Built
- Shader cache: Dynamic capacity (min 15 or 50% of presets), WGSL intermediate caching, zero disk I/O for cached preset switches
- Zero heap allocations: Stack-allocated samples buffer, borrowed FFT output slices in hot path
- Auto-scale resolution: Removed `--resolution` and `--grid` flags, terminal-aware render target scaling with aspect ratio preservation
- Async double-buffered readback: Eliminated main loop stalls, pre-allocated pixel buffer recycling
- Preset cycling crash fix: Request ID-based callback validation for GPU buffer state

### What Worked
- All 4 phases were independent (no dependencies between them) — true parallel execution possible
- Phase ordering (cache → EQ → resolution → readback) was logical: simplest to most complex
- Dynamic cache sizing (min 15 or 50%) handles both small and large preset collections
- Double-buffered async readback simpler than background thread approach
- Request ID validation fixed the preset cycling crash in a single focused commit

### What Was Inefficient
- Phase details in ROADMAP.md still had "Plans: TBD" — plan phase should have been more granular
- No SUMMARY.md or VERIFICATION.md files for v0.85 phases (phase directories cleaned up before archival)
- Aspect ratio fix required a follow-up commit (d592b71) after initial implementation

### Patterns Established
- Dynamic cache sizing formula: `max(15, total_presets / 2)` — adapts to library size
- `map_current_write_buffer` with request ID validation: pattern for safe async GPU mapping
- Stack-allocated `[0.0f32; 4096]` for fixed-size hot-path buffers: zero alloc pattern
- Cell aspect ratio preservation: `grid_height * scale * (1.0 / cell_aspect_ratio)` for square pixel mapping

### Key Lessons
1. Independent phases with clear boundaries enable true parallel execution — consider this when planning future milestones
2. The "Plans: TBD" in ROADMAP.md is a signal that the plan phase needs more granular task breakdown before execution
3. Aspect ratio math is subtle — test across multiple terminal font configurations early

### Cost Observations
- Model mix: single model used throughout
- Sessions: 1 (continuous)
- Notable: 4 phases, 10 plans, 13 commits, +621/-240 lines — all in ~2 hours

---

## Cross-Milestone Trends

### Process Evolution

| Milestone | Sessions | Phases | Key Change |
|-----------|----------|--------|------------|
| v0.8 | 1 | 6 | Initial milestone — established GSD workflow |
| v0.81 | 1 | 3 | Bug fixes — playback, seek, navigation |
| v0.85 | 1 | 4 | Performance — cache, zero-alloc, auto-scale, async readback |

### Cumulative Quality

| Milestone | Tests | Coverage | Zero-Dep Additions |
|-----------|-------|----------|-------------------|
| v0.8 | 84 | Audio core covered | 0 new deps |
| v0.81 | 85 | Audio core + seek | 0 new deps |
| v0.85 | 91 | Audio core + GPU readback | 0 new deps |

### Top Lessons (Verified Across Milestones)

1. Debt-first ordering prevents cascading failures during feature development
2. Atomic commits per task enable safe rollback and clear git history
