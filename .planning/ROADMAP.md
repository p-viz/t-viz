# Roadmap: t-viz

## Milestones

- ✅ **v0.8 Debt Cleanup & Multi-Pass** — Phases 1-6 (shipped 2026-05-30)
- ✅ **v0.81 Bug Fixes** — Phases 7-9 (shipped 2026-05-31)

## Phases

<details>
<summary>✅ v0.8 Debt Cleanup & Multi-Pass (Phases 1-6) — SHIPPED 2026-05-30</summary>

- [x] Phase 1: Critical Safety & Build Fix (2/2 plans) — completed 2026-05-30
- [x] Phase 2: Big File Splitting (3/3 plans) — completed 2026-05-30
- [x] Phase 3: Performance & Name Alignment (3/3 plans) — completed 2026-05-30
- [x] Phase 4: Audio Tests & Built-in Cleanup (3/3 plans) — completed 2026-05-30
- [x] Phase 5: Multi-Pass Features (5/5 plans) — completed 2026-05-30
- [x] Phase 6: Documentation (3/3 plans) — completed 2026-05-30

</details>

<details>
<summary>✅ v0.81 Bug Fixes (Phases 7-9) — SHIPPED 2026-05-31</summary>

- [x] Phase 7: Playback End Handling — PLAY-01, PLAY-02, PLAY-03 — completed 2026-05-31
- [x] Phase 8: Seek Time Alignment — SEEK-01 — completed 2026-05-31
- [x] Phase 9: Navigation Fixes — NAV-01, NAV-02 — completed 2026-05-31

</details>

<details>
<summary>🔲 v0.85 Performance Improvements (Phases 10-13)</summary>

- [ ] Phase 10: Shader Cache — CACHE-01, CACHE-02, CACHE-03
- [ ] Phase 11: EQ Buffer Pre-allocation — EQ-01, EQ-02
- [ ] Phase 12: Auto-scale Resolution — REND-01, REND-02, REND-03
- [ ] Phase 13: Async GPU Readback — READ-01, READ-02

</details>

## Phase Details

### Phase 10: Shader Cache
**Goal**: Eliminate redundant shader file I/O and Naga transpilation on preset switches by increasing cache capacity and caching compiled WGSL intermediate output.
**Depends on**: Nothing
**Requirements**: CACHE-01, CACHE-02, CACHE-03
**Success Criteria** (what must be TRUE):
  1. Effect registry cache holds 15 entries instead of the previous 10
  2. Hot-reloaded shader that hasn't changed skips Naga transpilation and only recompiles GPU pipeline
  3. Switching to a previously-loaded preset that is still in cache completes without any disk I/O or shader compilation
**Plans**: TBD

### Phase 11: EQ Buffer Pre-allocation
**Goal**: Eliminate per-frame heap allocations in EQ bin processing by pre-allocating all intermediate buffers in `EqBinCenters::process()`.
**Depends on**: Nothing
**Requirements**: EQ-01, EQ-02
**Success Criteria** (what must be TRUE):
  1. `EqBinCenters::process()` no longer allocates intermediate buffers during per-frame execution
  2. EQ bin values (20Hz–16kHz, 512 bins, Gaussian-weighted averaging) are numerically identical to pre-refactor output
**Plans**: TBD

### Phase 12: Auto-scale Resolution
**Goal**: Remove manual `--resolution` and `--grid` CLI flags and auto-scale GPU render target dimensions to the terminal character grid while preserving visual output.
**Depends on**: Nothing
**Requirements**: REND-01, REND-02, REND-03
**Success Criteria** (what must be TRUE):
  1. `--resolution` and `--grid` flags are removed and the application auto-detects terminal grid dimensions at startup
  2. Render target aspect ratio is preserved so audio visualizations maintain correct proportions regardless of terminal cell shape, may need to review/amend current scaling methods for existing shaders, milkdrop specifically currently has some hard-coded values.
  3. Terminal character grid output looks visually equivalent to the previous fixed-resolution behavior
**Plans**: TBD
**UI hint**: yes

### Phase 13: Async GPU Readback
**Goal**: Eliminate main loop stalls caused by synchronous GPU readback by implementing double-buffered async mapping.
**Depends on**: Nothing
**Requirements**: READ-01, READ-02
**Success Criteria** (what must be TRUE):
  1. GPU readback no longer blocks the main loop — terminal render continues while GPU mapping completes
  2. Visual output remains correct — pixel data used for terminal output is always from a complete previous frame, no torn or stale frames
**Plans**: TBD

## Progress

| Phase | Milestone | Plans Complete | Status | Completed |
|-------|-----------|----------------|--------|-----------|
| 10. Shader Cache | v0.85 | 0/3 | Not started | - |
| 11. EQ Buffer Pre-allocation | v0.85 | 0/2 | Not started | - |
| 12. Auto-scale Resolution | v0.85 | 0/3 | Not started | - |
| 13. Async GPU Readback | v0.85 | 0/2 | Not started | - |
