---
gsd_state_version: 1.0
milestone: v0.85
milestone_name: Performance Improvements
status: executing
last_updated: "2026-06-02T12:03:36.929Z"
last_activity: 2026-06-02 -- Phase 14 execution started
progress:
  total_phases: 1
  completed_phases: 0
  total_plans: 5
  completed_plans: 3
  percent: 60
---

# State: t-viz

## Milestone Progress

| Milestone | Phases | Status |
|-----------|--------|--------|
| v0.8 Debt Cleanup & Multi-Pass | 1-6 | ✅ Shipped 2026-05-30 |
| v0.81 Bug Fixes | 7-9 | ✅ Shipped 2026-05-31 |
| v0.85 Performance Improvements | 10-13 | ✅ Shipped 2026-05-31 |
| v0.85 MilkDrop Compliance | 14 | ✅ Phase 14 complete |

## Current Focus

Milestone v0.85 MilkDrop Compliance complete. Planning next milestone.
All 5 Phase 14 plans executed (4 complete, 1 partial with justification).
D-05 dev-mode gating fully functional. GLSL helpers deferred (requires per-preset approach).

## Project Reference

See: .planning/PROJECT.md (updated 2026-05-31)

**Core value:** Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.
**Current focus:** Phase 14 — milkdrop-compliance — COMPLETE

## Deferred Items

- Visual feedback when track ends — low priority, cosmetic
- Resume playback from seek position in shader — deferred, minor UX improvement
- Configurable preset cache size — deferred, low user impact
- Global gmegabuf isolation — deferred, low risk for local-only app
- New built-in visual effects — scope was cleanup, not new features
- wgpu version upgrade — stay pinned to 22 for stability
- main.rs main loop extraction — architectural debt, deferred from SPLT-01
- Previous track single-tap behavior change — current double-tap UX is intentional design
- GPU compute shader for EQ processing — deferred, CPU pre-allocation addresses allocation issue
- Expression complexity limits for MilkDrop presets — security concern, deferred
- Shader file size limits — security concern, deferred
- GLSL max/min vec2+scalar helpers — deferred, global macro override breaks existing presets (needs per-preset approach)

## Current Position

Phase: 14 (milkdrop-compliance) — COMPLETE
Plan: 5 of 5 (partial)
Status: Phase execution complete with documented limitations
Last activity: 2026-06-02 -- Phase 14 complete

## Accumulated Context

### Decisions

- Phase ordering: cache → EQ → resolution → readback (simplest to most complex, all independent)
- Cache size: dynamic minimum 15 or 50% of total presets (whichever is larger for small sets)
- WGSL intermediate caching: store transpiled WGSL string keyed by source hash
- Readback approach: double-buffered async mapping (not background thread — simpler)
- Resolution auto-scale: remove `--resolution` and `--grid` flags entirely
- Request ID validation: prevents GPU buffer state corruption on rapid preset switching
- Phase 14 scope: medium — 17 shipped presets + R-series smoke corpus, the 5 ROADMAP sub-tasks
- Phase 14 per_pixel: true per-pixel fragment-shader pass (fullscreen quad, +1 render pass)
- Phase 14 q-var: fold reads/writes into existing var<uniform> q_vars binding (no stack locals)
- Phase 14 loop/while: strict 32-iteration cap, fall back to single-iteration + log warning
- Phase 14 failure: keep cascading fallback; add visible info-bar status only in --dev-mode
- GLSL helpers (D-05): cannot use global #define max/min override — breaks existing milk presets using max(int, int)

### Roadmap Evolution

- Phase 14 added: milkdrop-compliance

### Todos

- Plan next milestone — identify next performance or feature area
- Profile preset switching latency after cache changes
- Test aspect ratio preservation across different terminal cell sizes
- Consider visual feedback when track ends (deferred item)
- Investigate per-preset GLSL helper injection for R-series presets (instead of global macro)
