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

- [x] Phase 10: Shader Cache — CACHE-01, CACHE-02, CACHE-03
- [x] Phase 11: Audio & FFT Heap Allocation Removal — EQ-01, EQ-02
- [x] Phase 12: Auto-scale Resolution — REND-01, REND-02, REND-03
- [x] Phase 13: Async GPU Readback — READ-01, READ-02

</details>

## Phase Details

### Phase 10: Shader Cache
**Goal**: Eliminate redundant shader file I/O and Naga transpilation on preset switches by increasing cache capacity, caching compiled WGSL intermediate output, and keeping shader source code loaded in memory.
**Depends on**: Nothing
**Requirements**: CACHE-01, CACHE-02, CACHE-03
**Success Criteria** (what must be TRUE):
  1. Effect registry cache capacity increases to 15 entries (dynamic size: max of 15 or 50% of total presets if larger).
  2. Hot-reloaded shader checks a hash of the content; if unchanged, it skips Naga transpilation and only recompiles the wgpu render pipeline.
  3. Switching to a previously-loaded preset completes with zero disk I/O and zero shader compilation by caching `ShaderSource` in-memory inside the preset registry metadata.
**Plans**: TBD

### Phase 11: Audio & FFT Heap Allocation Removal
**Goal**: Eliminate per-frame heap allocations in the hot path of the audio and FFT pipeline by pre-allocating the samples copy buffer in `main.rs` and returning borrowed slices from `FFTProcessor::process()`.
**Depends on**: Nothing
**Requirements**: EQ-01, EQ-02
**Success Criteria** (what must be TRUE):
  1. The frame samples copy buffer in `main.rs` is stack-allocated (`[0.0f32; 4096]`) or reused from a pre-allocated vector to avoid heap allocation.
  2. `FFTProcessor::process()` returns a borrowed slice reference `&[Complex<f32>]` pointing to its internal buffer instead of a cloned heap vector.
  3. EQ bin values (20Hz–16kHz, 512 bins, Gaussian-weighted averaging) are computed using zero heap allocations per frame and remain numerically identical to pre-refactor output.
**Plans**: TBD

### Phase 12: Auto-scale Resolution
**Goal**: Remove manual `--resolution` and `--grid` CLI flags, and auto-detect/scale GPU render target dimensions to the terminal character grid while preserving the visual aspect ratio.
**Depends on**: Nothing
**Requirements**: REND-01, REND-02, REND-03
**Success Criteria** (what must be TRUE):
  1. `--resolution` and `--grid` flags are removed; the application automatically queries terminal grid dimensions at startup and on resize events.
  2. Render target aspect ratio is preserved by setting the render texture height to `grid_height * scale * (1.0 / cell_aspect_ratio)` (e.g. `2 * grid_height * scale` when the font cell width/height aspect ratio is 0.5), so each character cell maps to a square region in the viewport.
  3. Terminal character grid output looks visually correct and undistorted, matching the visual quality and proportions of the previous fixed-resolution behavior.
**Plans**: TBD
**UI hint**: yes

### Phase 13: Async GPU Readback
**Goal**: Eliminate main loop stalls caused by synchronous GPU readback and avoid per-frame pixel buffer allocations by implementing double-buffered async mapping and recycling a pre-allocated pixel buffer.
**Depends on**: Nothing
**Requirements**: READ-01, READ-02
**Success Criteria** (what must be TRUE):
  1. GPU readback uses two alternating buffers (`readback_buffer_a` and `readback_buffer_b`) mapped asynchronously, allowing the main loop to continue without blocking on `device.poll(wgpu::Maintain::Wait)`.
  2. `readback_pixels()` copies data into a pre-allocated mutable slice or buffer passed as an argument, eliminating the per-frame `Vec<u8>` heap allocation.
  3. Visual output remains correct and stable — pixel data used for terminal output is always from a complete completed previous frame, with no tearing or stale frame issues.
**Plans**: TBD

## Progress

| Phase | Milestone | Plans Complete | Status | Completed |
|-------|-----------|----------------|--------|-----------|
| 10. Shader Cache | v0.85 | 3/3 | Completed | 2026-05-31 |
| 11. Audio & FFT Heap Allocation Removal | v0.85 | 2/2 | Completed | 2026-05-31 |
| 12. Auto-scale Resolution | v0.85 | 3/3 | Completed | 2026-05-31 |
| 13. Async GPU Readback | v0.85 | 2/2 | Completed | 2026-05-31 |
