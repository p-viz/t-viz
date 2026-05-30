---
phase: 04-audio-tests-built-in-cleanup
plan: 02
subsystem: testing
tags: unit-tests, audio, seek, loader, wav, synthetic-fixtures

# Dependency graph
requires:
  - phase: 01-error-handling-safety
    provides: Error-handling patterns and poison recovery
  - phase: 02-big-file-splitting
    provides: Audio module file structure (seek.rs, loader.rs)
provides:
  - "SeekTarget struct unit tests (construction, zero, large, millis precision)"
  - "AudioLoader format detection tests with synthetic in-memory WAV fixtures"
  - "AudioLoader error-handling tests (NotFound, UnsupportedFormat)"
affects: [05-features-multi-pass, 06-docs-cleanup]

# Tech tracking
tech-stack:
  added: []
  patterns:
    - "#[cfg(test)] mod tests { use super::*; } inline test module pattern"
    - "Synthetic WAV file fixture helper for format detection testing"
    - "Temp directory lifecycle management in tests (create_dir_all, remove_file, remove_dir)"

key-files:
  created: []
  modified:
    - src/audio/seek.rs - Added 4 SeekTarget unit tests
    - src/audio/loader.rs - Added 4 AudioLoader unit tests with synthetic WAV helper

key-decisions:
  - "Synthetic WAV files created in system temp dir with process ID suffix for isolation"
  - "write_test_wav helper accepts sample_rate and channels as parameters for reuse across tests"
  - "PCM 16-bit mono/stereo WAV format used for minimal valid audio fixtures"

requirements-completed: [TEST-02, TEST-03]

# Metrics
duration: 12min
completed: 2026-05-30
---

# Phase 4 Plan 2: Audio Unit Tests Summary

**SeekTarget struct unit tests (construction, zero, large, millis) and AudioLoader format detection tests with synthetic WAV file fixtures**

## Performance

- **Duration:** 12 min
- **Started:** 2026-05-30T17:13:00Z
- **Completed:** 2026-05-30T17:25:40Z
- **Tasks:** 2
- **Files modified:** 2

## Accomplishments

- **SeekTarget unit tests:** 4 pure data-structure tests covering construction with Duration::from_secs(30), Duration::ZERO edge case, large duration (999,999s), and millisecond precision via Duration::from_millis(1500)
- **AudioLoader format detection tests:** 4 tests including synthetic PCM WAV load-and-verify at 44100Hz mono, 22050Hz stereo, file-not-found error handling (AudioError::NotFound), and invalid-format rejection (plain text with .wav extension)
- **Synthetic WAV fixture helper:** `write_test_wav()` function creates minimal valid RIFF/WAVE/PCM files from sample_rate and channels parameters, enabling format detection testing without external audio file dependencies
- **No regressions:** Full suite expanded from 66 to 74 tests, all passing

## Task Commits

Each task was committed atomically:

1. **Task 1: Add SeekTarget unit tests to seek.rs** - `c7b5037` (test)
2. **Task 2: Add AudioLoader format detection and error tests to loader.rs** - `7e9e0ac` (test)

### TDD Notes

Both tasks followed RED/GREEN TDD flow. The RED phase (test commit) was sufficient — the existing production code (SeekTarget struct, AudioLoader) already implements the behavior under test, so no GREEN implementation commit was needed. Tests validate existing functionality without driving new implementation.

## Files Created/Modified

- `src/audio/seek.rs` - Added `#[cfg(test)] mod tests` with 4 SeekTarget unit tests (construction, zero, large, millis)
- `src/audio/loader.rs` - Added `#[cfg(test)] mod tests` with write_test_wav helper and 4 AudioLoader tests (WAV detection, not-found, invalid format, alternate sample rate)

## Decisions Made

- **Temp directory isolation:** Tests use `std::env::temp_dir().join(format!("t_viz_test_{}", std::process::id()))` to prevent collisions between parallel test runs and ensure clean state
- **Flexible write_test_wav signature:** Helper accepts `sample_rate` and `channels` as parameters, enabling both the 44100Hz mono and 22050Hz stereo test cases from a single function
- **PCM 16-bit WAV format:** Minimal valid RIFF/WAVE header (44 bytes) + 8 silence samples (16 bytes) — the smallest valid WAV file that symphonia will successfully probe
- **Assertion style:** Simplified assertions to avoid Debug formatting requirement on `LoadedAudio` (which doesn't derive Debug). Uses `.is_ok()` without format arguments.

## Deviations from Plan

None - plan executed exactly as written.

## Issues Encountered

- **LoadedAudio lacks Debug derive:** Initial assertions used `{:?}` formatting in assertion messages, which failed to compile because `LoadedAudio` doesn't implement `Debug`. Fixed by removing the format arguments from assertions — the plain `.is_ok()` assertion is sufficient for test clarity.

## Threat Surface Scan

No new network endpoints, auth paths, file access patterns, or schema changes at trust boundaries introduced.

## Next Phase Readiness

- Audio unit tests for SeekTarget (TEST-03) and AudioLoader (TEST-02) are complete
- Ready for **04-03-PLAN.md** (Built-in effects unwrap cleanup: BLTN-01, BLTN-02, BLTN-03)

---

*Phase: 04-audio-tests-built-in-cleanup*
*Plan: 02*
*Completed: 2026-05-30*
