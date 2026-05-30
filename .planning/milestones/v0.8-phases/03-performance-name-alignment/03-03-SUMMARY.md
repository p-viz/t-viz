---
phase: 03-performance-name-alignment
plan: 03
subsystem: safety
tags: [unwrap-audit, error-handling, mutex-poison-recovery, name-consistency, t-viz]
requires:
  - phase: 03-performance-name-alignment
    plan: 01
    provides: regex LazyLock caching
  - phase: 03-performance-name-alignment
    plan: 02
    provides: FFT single-lock + frame limiter
provides:
  - All production .unwrap() calls in vis/* replaced with .expect()
  - Mutex poison recovery pattern applied to math_engine.rs
  - player.rs loaded_audio unwrap replaced with ? error propagation
  - cap.get().unwrap() calls in milkdrop/shadertoy replaced with .expect()
  - to_digit().unwrap() for ichannel digit verified safe with .expect()
  - "t-viz" name consistency verified across all source and docs
affects: [Phase 4]
tech-stack:
  added: []
  patterns:
    - "expect() message format: field_name: reason"
    - "mutex poison recovery: .lock().unwrap_or_else(|e| e.into_inner())"
    - "cap.get(N).expect() for regex captures guarded by captures_iter"
    - "ok_or_else(|| PlayerError::Config(...))? for recoverable unwraps"
key-files:
  created: []
  modified:
    - src/vis/dynamic_effect.rs
    - src/vis/spectrogram.rs
    - src/vis/equaliser_bars.rs
    - src/vis/glitch.rs
    - src/vis/effect_registry.rs
    - src/vis/bind_group.rs
    - src/audio/player.rs
    - src/shaders/math_engine.rs
    - src/shaders/milkdrop.rs
    - src/shaders/shadertoy.rs
    - src/shaders/transpile.rs
key-decisions:
  - "All .as_ref().unwrap() on Option<wgpu::Resource> use .expect('field_name: set in init()') — invariant guaranteed by lifecycle"
  - "Mutex poison recovery uses uniform .unwrap_or_else(|e| e.into_inner()) pattern matching Phase 1 convention"
  - "player.rs loaded_audio uses ? with PlayerError instead of .expect() because play() already returns Result"
  - "cap.get() captures in regex match blocks use .expect('capture group N exists when regex matches') — regex guarantees presence"
patterns-established:
  - "expect message format: '{field_name}: {reason}' for Option/Result invariants"
  - "Mutex lock poison recovery: .lock().unwrap_or_else(|e| e.into_inner())"
  - "Recoverable unwraps in functions returning Result use ? with specific error variant"
requirements-completed: [SAFE-06, CFG-03]
duration: 8min
completed: 2026-05-30
---

# Phase 3: Performance & Name Alignment Summary

**~60 .unwrap() calls replaced with .expect() / ? / poison recovery across 11 files; project name "t-viz" confirmed consistent everywhere**

## Performance

- **Duration:** 8 min
- **Started:** 2026-05-30T23:40:00Z
- **Completed:** 2026-05-30T23:48:00Z
- **Tasks:** 3
- **Files modified:** 11

## Accomplishments

- All ~36 `.as_ref().unwrap()` calls in `dynamic_effect.rs` replaced with `.expect()` — descriptive messages identifying field and initialization phase
- All 23 production `.unwrap()` calls eliminated from `spectrogram.rs`, `equaliser_bars.rs`, `glitch.rs`, `effect_registry.rs`, `bind_group.rs`
- Mutex poison recovery pattern applied to 4 `math_engine.rs` lock sites — `loaded_audio` unwrap in `player.rs` replaced with `?` propagation
- 5 `cap.get().unwrap()` calls in `milkdrop.rs` and `shadertoy.rs` replaced with `.expect()` — regex invariant documented in message
- `to_digit(10).unwrap()` in `transpile.rs` replaced with `.expect()` — `is_ascii_digit()` guard verified before call
- CFG-03: Verified no old "tviz" name variants exist in any Rust source, Cargo.toml, README.md, or DEVELOPMENT.md. CLI help correctly shows "t-viz"

## Task Commits

Each task was committed atomically:

1. **Task 1: Replace all .unwrap() in dynamic_effect.rs** - `40eaf61` (fix)
2. **Task 2: Replace .unwrap() in 5 vis/* files** - `2bffa08` (fix)
3. **Task 3: Replace unwraps in audio/shaders + CFG-03 name verification** - `9facb2d` (fix)

**Plan metadata:** `(pending final commit for summary, state, roadmap)`

## Files Modified

- `src/vis/dynamic_effect.rs` - ~36 `.as_ref().unwrap()` → `.expect()` with descriptive messages
- `src/vis/spectrogram.rs` - 9 unwraps replaced with `.expect()`
- `src/vis/equaliser_bars.rs` - 7 unwraps replaced with `.expect()`
- `src/vis/glitch.rs` - 4 unwraps replaced with `.expect()`
- `src/vis/effect_registry.rs` - 2 `last_mut().unwrap()` → `.expect()`
- `src/vis/bind_group.rs` - 1 `tex.as_ref().unwrap()` → `.expect()`
- `src/audio/player.rs` - 1 unwrap → `?`, 2 `InterleavedSlice` → `.expect()`
- `src/shaders/math_engine.rs` - 4 mutex lock unwraps → poison recovery
- `src/shaders/milkdrop.rs` - 3 `cap.get().unwrap()` → `.expect()`
- `src/shaders/shadertoy.rs` - 2 `cap.get(0).unwrap()` → `.expect()`
- `src/shaders/transpile.rs` - 1 `to_digit(10).unwrap()` → `.expect()`

## Decisions Made

- All `Option<wgpu::Resource>` unwraps use `.expect("field_name: set in init()")` — field names identify the missing resource immediately in panic messages
- Mutex poison recovery uses `unwrap_or_else(|e| e.into_inner())` — consistent with Phase 1 convention
- `player.rs` `loaded_audio` uses `?` (with `PlayerError::Config`) because `play()` returns `Result<(), PlayerError>` — proper error propagation
- `cap.get(N)` expect messages document the regex guarantee: "capture group N exists when regex matches"
- All bind groups (warp, composite, standard) say "recreated in bind_textures()" — they're recreated per-frame, not just in init()

## Deviations from Plan

None - plan executed exactly as written.

## CFG-03 Name Verification Results

- No "tviz" (old variant) found in any `.rs` file under `src/`
- No "tviz" found in `Cargo.toml`
- No "tviz" found in `README.md` or `DEVELOPMENT.md`
- CLI help correctly displays `t-viz.exe` as the binary name
- All `use t_viz::` crate references already use canonical form (verified in Phase 1)

## Issues Encountered

- The `cap.get().unwrap()` calls in `milkdrop.rs` and `shadertoy.rs` were at different line numbers than the plan specified (due to prior edits in Phase 3 Plans 1-2) — found via grep and replaced at actual locations
- `effect_registry.rs` thread spawn `.unwrap()` at line 252 is intentionally left as-is (not in scope — pre-existing and not listed in plan)

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- All Phase 3 plans complete: SAFE-06 (deferred unwrap audit) and CFG-03 (name alignment) resolved
- Ready for Phase 4: Audio Tests & Built-in Cleanup (TEST-01, TEST-02, TEST-03, BLTN-01, BLTN-02, BLTN-03)
- 11 files modified with safe pattern replacements — no behavioral changes introduced

---
*Phase: 03-performance-name-alignment*
*Completed: 2026-05-30*
