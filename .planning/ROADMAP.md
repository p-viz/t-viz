# Roadmap: t-viz

## Milestones

- ✅ **v0.8 Debt Cleanup & Multi-Pass** — Phases 1-6 (shipped 2026-05-30)
- ✅ **v0.81 Bug Fixes** — Phases 7-9 (shipped 2026-05-31)
- ✅ **v0.85 Performance Improvements** — Phases 10-13 (shipped 2026-05-31)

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
<summary>✅ v0.85 Performance Improvements (Phases 10-13) — SHIPPED 2026-05-31</summary>

- [x] Phase 10: Shader Cache — CACHE-01, CACHE-02, CACHE-03 — completed 2026-05-31
- [x] Phase 11: Audio & FFT Heap Allocation Removal — EQ-01, EQ-02 — completed 2026-05-31
- [x] Phase 12: Auto-scale Resolution — REND-01, REND-02, REND-03 — completed 2026-05-31
- [x] Phase 13: Async GPU Readback — READ-01, READ-02 — completed 2026-05-31

</details>

## Progress

| Phase | Milestone | Plans Complete | Status | Completed |
|-------|-----------|----------------|--------|-----------|
| 1. Critical Safety & Build Fix | v0.8 | 2/2 | Complete | 2026-05-30 |
| 2. Big File Splitting | v0.8 | 3/3 | Complete | 2026-05-30 |
| 3. Performance & Name Alignment | v0.8 | 3/3 | Complete | 2026-05-30 |
| 4. Audio Tests & Built-in Cleanup | v0.8 | 3/3 | Complete | 2026-05-30 |
| 5. Multi-Pass Features | v0.8 | 5/5 | Complete | 2026-05-30 |
| 6. Documentation | v0.8 | 3/3 | Complete | 2026-05-30 |
| 7. Playback End Handling | v0.81 | 1/1 | Complete | 2026-05-31 |
| 8. Seek Time Alignment | v0.81 | 1/1 | Complete | 2026-05-31 |
| 9. Navigation Fixes | v0.81 | 1/1 | Complete | 2026-05-31 |
| 10. Shader Cache | v0.85 | 3/3 | Complete | 2026-05-31 |
| 11. Audio & FFT Heap Allocation Removal | v0.85 | 2/2 | Complete | 2026-05-31 |
| 12. Auto-scale Resolution | v0.85 | 3/3 | Complete | 2026-05-31 |
| 13. Async GPU Readback | v0.85 | 2/2 | Complete | 2026-05-31 |

### Phase 14: milkdrop-compliance

Replace single-iteration loop/while with an AST walker (highest impact, unblocks the entire R-series).
Writeback q1..q32 local writes in the warp shader to the MilkDrop uniform buffer before exit, or fold q-var reads into a single var<uniform> instead of stack locals.
Capture per_pixel writes to dx/dy/cx/cy/sx/sy/warp/zoom/rot into the warp mesh or ideally run per_pixel as a true per-vertex pass.
Add sampler_worms (alias to sampler_noise_lq) or remove the local declaration reference.
Add max(vec2, scalar) and similar overloads to the GLSL helper set if any R-series warp shaders rely on them.

**Goal:** Make t-viz's MilkDrop (.milk) preset transpiler compliant with project-m's reference semantics, enabling the R-series community presets to render correctly.
**Requirements**: MILK-01..07
**Depends on:** Phase 13
**Plans:** 5 plans

Plans:
- [x] 14-01 — D-04 AST walker (loop/while)
- [x] 14-02 — D-04 sampler_worms alias
- [x] 14-03 — D-03 q-var refactor (storage buffer)
- [ ] 14-04 — D-02 per_pixel fragment pass
- [ ] 14-05 — D-05 GLSL helpers + dev gating
