# Requirements: t-viz

**Defined:** 2026-05-29
**Core Value:** Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.

## v1 Requirements

### Error Handling & Safety (DEBT-01, DEBT-02)

- [x] **SAFE-01**: Replace unwrap() with ? propagation in main.rs (all 18+ instances)
- [x] **SAFE-02**: Replace unwrap() with ? propagation in gpu.rs (all 6+ instances)
- [x] **SAFE-03**: Replace unwrap() with ? propagation in hot_reload.rs (all 5+ instances)
- [x] **SAFE-04**: Fix mutex lock().unwrap() patterns with poison recovery across all modules
- [x] **SAFE-05**: Add catch_unwind guard outside main loop for terminal cleanup on panic
- [x] **SAFE-06**: Deferred unwrap() audit for non-critical modules (dynamic_effect, vis, audio, shaders)

### Monolithic File Splitting (DEBT-03)

- [x] **SPLT-01**: Split main.rs (~1084 lines) — extract main loop into dedicated orchestrator module
- [x] **SPLT-02**: Split dynamic_effect.rs (~1231 lines) — extract pipeline creation, bind group helpers
- [x] **SPLT-03**: Split math_engine.rs (~1702 lines) — extract into per-pass evaluator modules

### Build & Configuration (DEBT-04, DEBT-08, DEBT-09, DEBT-11)

- [x] **CFG-01**: Fix build.rs parent-path chain fragility — use CARGO_MANIFEST_DIR
- [x] **CFG-02**: Fix 60fps frame limiter to respect --refresh-rate CLI arg
- [x] **CFG-03**: Align all code/docs to canonical name "t-viz"

### Performance & Correctness (DEBT-05, DEBT-06)

- [x] **PERF-01**: Move regex compilation to OnceLock/LazyLock statics in milkdrop.rs, transpile.rs, isf.rs, shadertoy.rs
- [x] **PERF-02**: Fix redundant FFT buffer triple-locking — lock once per frame

### Testing (DEBT-07)

- [x] **TEST-01**: Add unit tests for audio engine core (player decode loop, resampler init)
- [x] **TEST-02**: Add unit tests for AudioLoader (file probe, format detection)
- [x] **TEST-03**: Add unit tests for SeekTarget logic

### Built-in Effects Cleanup (DEBT-10)

- [x] **BLTN-01**: Apply debt fixes to Equaliser Bars effect (unwrap→?, no behavior change)
- [x] **BLTN-02**: Apply debt fixes to Spectrogram effect (unwrap→?, no behavior change)
- [x] **BLTN-03**: Apply debt fixes to Glitch effect (unwrap→?, no behavior change)

### Multi-Pass Features (FEAT-01, FEAT-02)

- [ ] **FEAT-01**: Full multi-pass for ShaderToy JSON presets (Buffers A-D) using MilkDrop pipeline
- [ ] **FEAT-02**: ISF multi-pass support using MilkDrop pipeline

### Documentation (DOCS-01)

- [ ] **DOCS-01**: Update README.md to reflect current feature set
- [ ] **DOCS-02**: Update DEVELOPMENT.md to reflect current workflow and capabilities
- [ ] **DOCS-03**: Update COMPATIBILITY.md to reflect current transpilation support

## v2 Requirements

### Performance

- **PERF-03**: Configurable preset cache size — make dynamic based on total preset count
- **PERF-04**: Async GPU readback with double-buffering — decouple render from readback stall

### Safety

- **SAFE-07**: Full unwrap() audit of all remaining modules (deferred from SAFE-06)

## Out of Scope

| Feature | Reason |
|---------|--------|
| New built-in visual effects | Scope is cleanup/refactor; no new visuals |
| wgpu version upgrade | Pin to 22 for stability during refactors |
| Global gmegabuf isolation | Low risk for local-only app |
| Render resolution auto-scaling | Minor optimization, defer |
| .gitignore presets fix | Keep current behavior |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| SAFE-01 | Phase 1 | Complete |
| SAFE-02 | Phase 1 | Complete |
| SAFE-03 | Phase 1 | Complete |
| SAFE-04 | Phase 1 | Complete |
| SAFE-05 | Phase 1 | Complete |
| SAFE-06 | Phase 3 | Complete |
| SPLT-01 | Phase 2 | Complete |
| SPLT-02 | Phase 2 | Complete |
| SPLT-03 | Phase 2 | Complete |
| CFG-01 | Phase 1 | Complete |
| CFG-02 | Phase 3 | Complete |
| CFG-03 | Phase 3 | Complete |
| PERF-01 | Phase 3 | Complete |
| PERF-02 | Phase 3 | Complete |
| TEST-01 | Phase 4 | Complete |
| TEST-02 | Phase 4 | Complete |
| TEST-03 | Phase 4 | Complete |
| BLTN-01 | Phase 4 | Complete |
| BLTN-02 | Phase 4 | Complete |
| BLTN-03 | Phase 4 | Complete |
| FEAT-01 | Phase 5 | Pending |
| FEAT-02 | Phase 5 | Pending |
| DOCS-01 | Phase 6 | Pending |
| DOCS-02 | Phase 6 | Pending |
| DOCS-03 | Phase 6 | Pending |

**Coverage:**
- v1 requirements: 27 total
- Mapped to phases: 27 ✓
- Unmapped: 0 ✓

---
*Requirements defined: 2026-05-29*
*Last updated: 2026-05-30 — Phases 1-3 requirements marked complete*
