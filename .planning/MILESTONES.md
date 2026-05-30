# Milestones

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
