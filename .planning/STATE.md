---
gsd_state_version: 1.0
milestone: v0.85
milestone_name: Performance Improvements
status: completed
last_updated: "2026-05-31T18:10:00.000Z"
last_activity: 2026-05-31
progress:
  total_phases: 4
  completed_phases: 4
  total_plans: 10
  completed_plans: 10
  percent: 100
---

# State: t-viz

## Milestone Progress

| Milestone | Phases | Status |
|-----------|--------|--------|
| v0.8 Debt Cleanup & Multi-Pass | 1-6 | ✅ Shipped 2026-05-30 |
| v0.81 Bug Fixes | 7-9 | ✅ Shipped 2026-05-31 |
| v0.85 Performance Improvements | 10-13 | ✅ Shipped 2026-05-31 |

## Current Focus

Milestone v0.85 Performance Improvements shipped. All performance enhancements complete. Planning next milestone.

## Project Reference

See: .planning/PROJECT.md (updated 2026-05-31)

**Core value:** Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.
**Current focus:** Planning next milestone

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

## Current Position

Phase: All completed (10-13)
Plan: —
Status: Milestone v0.85 shipped — 4 phases successfully implemented, verified, and committed.
Last activity: 2026-05-31 — v0.85 Performance Improvements milestone completed. All 91 tests pass successfully.

## Accumulated Context

### Decisions
- Phase ordering: cache → EQ → resolution → readback (simplest to most complex, all independent)
- Cache size: dynamic minimum 15 or 50% of total presets (whichever is larger for small sets)
- WGSL intermediate caching: store transpiled WGSL string keyed by source hash
- Readback approach: double-buffered async mapping (not background thread — simpler)
- Resolution auto-scale: remove `--resolution` and `--grid` flags entirely
- Request ID validation: prevents GPU buffer state corruption on rapid preset switching

### Todos
- Plan next milestone — identify next performance or feature area
- Profile preset switching latency after cache changes
- Test aspect ratio preservation across different terminal cell sizes
- Consider visual feedback when track ends (deferred item)
