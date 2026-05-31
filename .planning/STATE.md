---
gsd_state_version: 1.0
milestone: v0.85
milestone_name: Performance Improvements
status: planning
last_updated: "2026-05-31T15:04:25.393Z"
last_activity: 2026-05-31
progress:
  total_phases: 0
  completed_phases: 0
  total_plans: 0
  completed_plans: 0
  percent: 0
---

# State: t-viz

## Milestone Progress

| Milestone | Phases | Status |
|-----------|--------|--------|
| v0.8 Debt Cleanup & Multi-Pass | 1-6 | ✅ Shipped 2026-05-30 |
| v0.81 Bug Fixes | 7-9 | ✅ Shipped 2026-05-31 |

## Current Focus

Planning next milestone — no active phases.

## Project Reference

See: .planning/PROJECT.md (updated 2026-05-31)

**Core value:** Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.
**Current focus:** Planning next milestone

## Deferred Items

- Visual feedback when track ends — low priority, cosmetic
- Resume playback from seek position in shader — deferred, minor UX improvement
- Configurable preset cache size — deferred, low user impact
- Async GPU readback — deferred, too complex for current milestone
- Global gmegabuf isolation — deferred, low risk for local-only app
- Render resolution auto-scaling — deferred, minor optimization
- New built-in visual effects — scope was cleanup, not new features
- wgpu version upgrade — stay pinned to 22 for stability
- main.rs main loop extraction — architectural debt, deferred from SPLT-01
- Previous track single-tap behavior change — current double-tap UX is intentional design

## Current Position

Phase: Not started (defining requirements)
Plan: —
Status: Defining requirements
Last activity: 2026-05-31 — Milestone v0.85 started
