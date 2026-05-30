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

## Cross-Milestone Trends

### Process Evolution

| Milestone | Sessions | Phases | Key Change |
|-----------|----------|--------|------------|
| v0.8 | 1 | 6 | Initial milestone — established GSD workflow |

### Cumulative Quality

| Milestone | Tests | Coverage | Zero-Dep Additions |
|-----------|-------|----------|-------------------|
| v0.8 | 84 | Audio core covered | 0 new deps |

### Top Lessons (Verified Across Milestones)

1. Debt-first ordering prevents cascading failures during feature development
2. Atomic commits per task enable safe rollback and clear git history
