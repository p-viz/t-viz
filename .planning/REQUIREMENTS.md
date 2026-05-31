# Requirements: t-viz — v0.85 Performance Improvements

**Defined:** 2026-05-31
**Core Value:** Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.

## v0.85 Requirements

### GPU Readback

- [ ] **READ-01**: GPU readback no longer blocks the main loop — use double-buffered readback with async mapping so the terminal render loop continues while GPU readback completes
- [ ] **READ-02**: Visual output remains correct after readback optimization — pixel data from readback is always used for the next frame's terminal output, no torn or stale frames

### Render Resolution

- [ ] **REND-01**: Render resolution auto-scales to terminal grid size — remove `--resolution` and `--grid` CLI flags, compute optimal GPU render target dimensions from detected terminal character cell dimensions
- [ ] **REND-02**: Aspect ratio is preserved during auto-scaling — render targets maintain correct audio visualization proportions regardless of terminal character cell aspect ratio
- [ ] **REND-03**: Grid character positioning is visually equivalent — the terminal character grid output looks identical to the previous behavior after resolution scaling change

### EQ Buffer Pre-allocation

- [ ] **EQ-01**: `EqBinCenters::process()` no longer allocates intermediate buffers per-frame — all intermediate data structures are pre-allocated and reused across frames
- [ ] **EQ-02**: EQ bin values remain numerically equivalent — pre-allocation does not change the computed bin values (20Hz–16kHz, 512 bins, Gaussian-weighted averaging)

### Shader Cache

- [ ] **CACHE-01**: Effect registry cache size increases from 10 to a dynamic size based on total preset count (minimum 20, or 50% of total presets if fewer than 40)
- [ ] **CACHE-02**: Compiled WGSL intermediate output is cached alongside compiled pipelines — on shader file change (hot-reload), Naga transpilation is skipped if source hash matches, only GPU pipeline recompilation occurs
- [ ] **CACHE-03**: Preset switching latency is reduced for cached presets — switching to a previously-loaded preset that is still in cache completes without any disk I/O or shader compilation

## Out of Scope

| Feature | Reason |
|---------|--------|
| GPU compute shader for EQ processing | Too complex for v0.85, CPU pre-allocation addresses the allocation issue |
| Expression complexity limits for MilkDrop presets | Security concern from CONCERNS.md, not performance |
| Shader file size limits | Security concern from CONCERNS.md, not performance |
| Global gmegabuf isolation | Security concern from CONCERNS.md, not performance |
| Async GPU readback via background thread | Double-buffered async mapping is simpler and sufficient |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| READ-01 | Phase 13 | Pending |
| READ-02 | Phase 13 | Pending |
| REND-01 | Phase 12 | Pending |
| REND-02 | Phase 12 | Pending |
| REND-03 | Phase 12 | Pending |
| EQ-01 | Phase 11 | Pending |
| EQ-02 | Phase 11 | Pending |
| CACHE-01 | Phase 10 | Pending |
| CACHE-02 | Phase 10 | Pending |
| CACHE-03 | Phase 10 | Pending |

**Coverage:**
- v0.85 requirements: 10 total
- Mapped to phases: 10
- Unmapped: 0 ✓

---
*Requirements defined: 2026-05-31*
*Last updated: 2026-05-31 after v0.85 roadmap creation*
