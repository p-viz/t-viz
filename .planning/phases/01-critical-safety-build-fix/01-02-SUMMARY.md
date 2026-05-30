---
phase: 01-critical-safety-build-fix
plan: 02
subsystem: safety
tags: [mutex, poison-recovery, raii, terminal-guard, catch-unwind]

# Dependency graph
requires:
  - phase: 01-01
    provides: lock_safe pattern for gpu.rs + hot_reload, build.rs deterministic paths
provides:
  - Mutex poison recovery on all 5 lock() calls in main.rs
  - RAII TerminalGuard guaranteeing terminal cleanup on all exit paths
  - Structural catch_unwind guard integrity after refactoring
affects: [02-splitting, 05-features-ha]

# Tech tracking
tech-stack:
  added: []
  patterns:
    - "Mutex poison recovery: .lock().unwrap_or_else(|e| e.into_inner())"
    - "RAII TerminalGuard with Drop for terminal state cleanup"
    - "Double-calling crossterm cleanup is idempotent per RESEARCH.md Pitfall 2"

key-files:
  created: []
  modified:
    - src/main.rs - 5 lock().unwrap() → poison recovery, TerminalGuard struct + Drop impl, refactored setup/cleanup

key-decisions:
  - "Used inline .unwrap_or_else(|e| e.into_inner()) instead of lock_safe helper for consistency with existing if-let Ok pattern"
  - "TerminalGuard defined inline in main.rs rather than a separate module — single-use struct at binary entry point"
  - "Manual KeyboardInput::cleanup() removed entirely — Drop handles all paths including init panics"

requirements-completed: [SAFE-01, SAFE-04, SAFE-05]

# Metrics
duration: 20min
completed: 2026-05-30
---

# Phase 01 Plan 02: Critical Safety & Build Fix — Mutex Poison Recovery + TerminalGuard

**Replaced 5 mutex lock().unwrap() calls with poison recovery, added RAII TerminalGuard guaranteeing terminal cleanup on all exit paths, and verified catch_unwind structural integrity.**

## Performance

- **Duration:** 20 min
- **Started:** 2026-05-30T14:48:00Z
- **Completed:** 2026-05-30T15:08:00Z
- **Tasks:** 3
- **Files modified:** 1

## Accomplishments

- All 5 `Mutex::lock().unwrap()` calls in main.rs replaced with `.lock().unwrap_or_else(|e| e.into_inner())` — eliminates panic cascades from poisoned mutexes on the effects registry and FFT buffer
- Added `TerminalGuard` RAII struct with `Drop` impl calling `KeyboardInput::cleanup()` — terminal always restored on normal exit, early return, and panic unwinding
- Refactored `main()` setup to use `TerminalGuard::new()` instead of direct `KeyboardInput::setup()` — covers initialization panics that the previous `catch_unwind` guard missed
- Removed manual `KeyboardInput::cleanup()` at end of `main()` — Drop handles all paths
- Verified `_guard` is scoped outside `catch_unwind`, panic handler runs before Drop, and `fn main()` remains `()`
- `if let Ok` patterns on `shared_state.lock()` (lines 664-716 in current file) preserved unchanged

## Task Commits

Each task was committed atomically:

1. **Task 1: Replace 5 lock().unwrap() calls with poison recovery** - `cc0751d` (fix)
2. **Task 2: Add TerminalGuard RAII struct, refactor setup/cleanup** - `10d2b79` (feat)
3. **Task 3: Verify catch_unwind guard integrity and structural consistency** - verification-only (no code changes)

## Files Created/Modified

- `src/main.rs` — 5 lock unwrap replacements + TerminalGuard struct + Drop impl + setup/cleanup refactoring

## Decisions Made

- **Inline pattern vs lock_safe helper:** Used inline `.unwrap_or_else(|e| e.into_inner())` directly at each call site rather than creating a `lock_safe()` helper function, because the existing `if let Ok` patterns on `shared_state.lock()` should not be changed and mixing approaches would reduce consistency
- **TerminalGuard inline in main.rs:** Defined the struct directly in `main.rs` rather than a separate module — it's a single-use struct at the binary entry point with no reason to be reusable
- **Manual cleanup removed:** Per RESEARCH.md Pitfall 2, double-calling `cleanup()` is harmless (crossterm idempotent), but removing it is RAII-idiomatic

## Deviations from Plan

None - plan executed exactly as written.

## Issues Encountered

None

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- Phase 1 critical safety work complete: mutex poison recovery across all 3 files (main.rs, gpu.rs, hot_reload.rs), TerminalGuard, build.rs fix
- Ready for Phase 1 plan 01-03 if it exists, or Phase 2 (splitting)
- All acceptance criteria verified: cargo build (no warnings), cargo test (66/66 pass)

---

*Phase: 01-critical-safety-build-fix*
*Completed: 2026-05-30*
