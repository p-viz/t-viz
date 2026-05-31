---
gsd_state_version: 1.0
milestone: v0.85
milestone_name: Performance Improvements
status: completed
last_updated: "2026-05-31T17:50:00.000Z"
last_activity: 2026-05-31
progress:
  total_phases: 4
  completed_phases: 4
  total_plans: 4
  completed_plans: 4
  percent: 100
---

# State: t-viz

## Milestone Progress

| Milestone | Phases | Status |
|-----------|--------|--------|
| v0.8 Debt Cleanup & Multi-Pass | 1-6 | ✅ Shipped 2026-05-30 |
| v0.81 Bug Fixes | 7-9 | ✅ Shipped 2026-05-31 |
| v0.85 Performance Improvements | 10-13 | ✅ Completed 2026-05-31 |

## Current Focus

Milestone v0.85 Performance Improvements completed successfully. All performance enhancements (shader cache, audio zero-alloc, auto-scaling aspect ratio, async double-buffered readback) are implemented and verified.

## Project Reference

See: .planning/PROJECT.md (updated 2026-05-31)

**Core value:** Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.
**Current focus:** v0.85 roadmap defined, awaiting planning

## Deferred Items

- Visual feedback when track ends — low priority, cosmetic
- Resume playback from seek position in shader — deferred, minor UX improvement
- Configurable preset cache size — deferred, low user impact
- Async GPU readback via background thread — deferred, double-buffered async mapping is simpler
- Global gmegabuf isolation — deferred, low risk for local-only app
- New built-in visual effects — scope was cleanup, not new features
- wgpu version upgrade — stay pinned to 22 for stability
- main.rs main loop extraction — architectural debt, deferred from SPLT-01
- Previous track single-tap behavior change — current double-tap UX is intentional design
- GPU compute shader for EQ processing — deferred, CPU pre-allocation addresses allocation issue

## Current Position

Phase: All completed (10-13)
Plan: —
Status: Milestone completed — 4 phases successfully implemented, verified, and committed.
Last activity: 2026-05-31 — v0.85 Performance Improvements milestone completed. All 91 tests pass successfully.

## Accumulated Context

### Decisions
- Phase ordering: cache → EQ → resolution → readback (simplest to most complex, all independent)
- Cache size: dynamic minimum 20 or 50% of total presets (whichever is larger for small sets)
- WGSL intermediate caching: store transpiled WGSL string keyed by source hash
- Readback approach: double-buffered async mapping (not background thread — simpler)
- Resolution auto-scale: remove `--resolution` and `--grid` flags entirely

### Todos
- Plan Phase 10 first (safest, lowest risk)
- Verify EQ pre-allocation produces identical bin values (unit test)
- Test aspect ratio preservation across different terminal cell sizes
- Profile preset switching latency before and after cache changes
