---
phase: 01-critical-safety-build-fix
plan: 01
subsystem: build-system, gpu-renderer, shader-hot-reload
tags: rust, wgpu, mutex, unwrap, crash-safety, build-system

# Dependency graph
requires: []
provides:
  - Deterministic build.rs preset output path with fallback (not fragile to Cargo directory restructuring)
  - Poison-safe mutex lock acquisition in GpuRenderer — 6 lock() calls now recover from poison
  - Safe hot-reload read_with_retry error handling — never panics on max_retries=0
affects: [all phases that touch build.rs, gpu.rs, or hot_reload.rs]

# Tech tracking
tech-stack:
  added: []
  patterns:
    - "Mutex poison recovery: .lock().unwrap_or_else(|e| e.into_inner())"
    - "Deterministic env var retrieval: .expect() with descriptive message"
    - "Safe Option unwrap: .map().unwrap_or_else(|| fallback)"

key-files:
  created: []
  modified:
    - build.rs
    - src/renderer/gpu.rs
    - src/shaders/hot_reload.rs

key-decisions:
  - "Preserved copy_dir_all unwrap() on line 38 file_name display (acceptable compile-time warning string)"
  - "Preserved render_frame map_err pattern at lines 288-293 (correct error-propagation pattern)"
  - "Preserved #[cfg(test)] lock().unwrap() calls in hot_reload tests (test framework catches panics)"
  - "Preserved existing .unwrap_or('unknown') calls at hot_reload lines 102-103 and 265-266 (have fallback values)"

patterns-established:
  - "Mutex poison recovery pattern: .lock().unwrap_or_else(|e| e.into_inner()) is canonical for all production lock() calls"
  - "build.rs env var retrieval uses .expect() with messages explaining which Cargo variable is missing"

requirements-completed: [SAFE-02, SAFE-03, SAFE-04, CFG-01]

# Metrics
duration: 5min
completed: 2026-05-30
---

# Phase 01 Plan 01: Critical Safety — Build/Mutex/HotReload Crash Vectors

**Three independent crash vectors fixed: build.rs fragile parent-path chain and bare unwraps, gpu.rs mutex lock().unwrap() calls that panic on poison, hot_reload.rs last_err.unwrap() that panics when max_retries=0**

## Performance

- **Duration:** 5 min
- **Started:** 2026-05-30T15:01:50+01:00
- **Completed:** 2026-05-30T15:03:38+01:00
- **Tasks:** 3
- **Files modified:** 3

## Accomplishments

- **build.rs**: All 4 bare `.unwrap()` calls replaced with `.expect()` (env vars) or `.unwrap_or_else()` (path fallback, IO operations). Parent-path chain now has a manifest_dir fallback instead of panicking when Cargo restructures output directories. IO operations have descriptive panic messages with source/dest paths.
- **src/renderer/gpu.rs**: All 6 `.lock().unwrap()` calls in production code paths replaced with `.lock().unwrap_or_else(|e| e.into_inner())` for mutex poison recovery. The `render_frame` method's `map_err` error-propagation pattern at lines 288-293 preserved unchanged.
- **src/shaders/hot_reload.rs**: `last_err.unwrap()` in `read_with_retry` replaced with `.map(|e| e.to_string()).unwrap_or_else(|| "no retries attempted".to_string())`. Error message now includes `max_retries` count. All 66 existing tests pass.

## Task Commits

Each task was committed atomically:

1. **Task 1: Fix build.rs** — `7b4aaf1` (fix)
2. **Task 2: Fix gpu.rs** — `21ce362` (fix)
3. **Task 3: Fix hot_reload.rs** — `c83122d` (fix)

## Files Created/Modified

- `build.rs` — 4 bare .unwrap() replaced with expect/unwrap_or_else; parent-path chain has manifest_dir fallback
- `src/renderer/gpu.rs` — 6 lock().unwrap() replaced with poison recovery; render_frame map_err preserved
- `src/shaders/hot_reload.rs` — last_err.unwrap() replaced with safe map/unwrap_or_else fallback

## Decisions Made

- **copy_dir_all unwrap preserved**: Line 38 file_name display `.unwrap().to_str().unwrap()` kept as-is — these are compile-time cargo:warning strings that only execute when presets are copied, acceptable risk.
- **render_frame map_err preserved**: Lines 288-293 use the correct `map_err(|_| GpuError::Other(...))?` pattern for error propagation in fallible render paths — intentionally not changed to poison recovery.
- **Test lock().unwrap() preserved**: `#[cfg(test)]` code in hot_reload.rs tests (lines 435, 444, 457, 466) use `.lock().unwrap()` — acceptable since test framework catches panics.
- **Existing .unwrap_or("unknown") preserved**: Lines 102-103 and 265-266 in hot_reload.rs use `.unwrap_or("unknown")` which has a fallback value and is safe.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Fixed type mismatch in build.rs parent-path fallback chain**
- **Found during:** Task 1 (build.rs fix)
- **Issue:** The plan specified `unwrap_or_else(|| { ... Path::new("presets").to_path_buf() })` after `.unwrap()` replacement on `Option<&Path>`, but the closure returns `PathBuf` while `.unwrap_or_else()` on `Option<&Path>` expects `&Path`. This caused a compile error.
- **Fix:** Moved `.join("presets")` inside a `.map()` call before `.unwrap_or_else()`, so both the success path and fallback path return `PathBuf` — making the types consistent.
- **Files modified:** build.rs
- **Verification:** `cargo build` succeeds, grep confirms correct patterns
- **Committed in:** `7b4aaf1` (Task 1 commit)

---

**Total deviations:** 1 auto-fixed (1 blocking)
**Impact on plan:** Required fix — the plan's code snippet had a type mismatch. Resolution was minimal (move `.join("presets")` into `.map()`) with no scope creep.

## Issues Encountered

None.

## User Setup Required

None — no external service configuration required.

## Next Phase Readiness

All three crash vectors fixed and verified:
- Build succeeds deterministically (`cargo build`)
- All 66 existing tests pass (`cargo test`)
- No bare `.lock().unwrap()` remains in gpu.rs production code
- No `last_err.unwrap()` remains in hot_reload.rs
- Ready for Plan 02 of Phase 01

## Self-Check: PASSED

- [x] build.rs exists on disk
- [x] src/renderer/gpu.rs exists on disk
- [x] src/shaders/hot_reload.rs exists on disk
- [x] SUMMARY.md exists on disk
- [x] Commit `7b4aaf1` (Task 1) exists
- [x] Commit `21ce362` (Task 2) exists
- [x] Commit `c83122d` (Task 3) exists
- [x] Commit `2805c8f` (Summary metadata) exists
- [x] `cargo build` succeeds
- [x] No `.lock().unwrap()` remains in gpu.rs production code
- [x] No `last_err.unwrap()` remains in hot_reload.rs
- [x] `cargo test` passes (66/66 tests)

---
*Phase: 01-critical-safety-build-fix*
*Completed: 2026-05-30*
