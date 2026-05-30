---
phase: 02-big-file-splitting
plan: 01
subsystem: refactoring
tags: main.rs, refactoring, module-extraction, cli, audio-scan, terminal-guard

requires:
  - phase: 01-safety-fixes
    provides: Cleaned up main.rs with removed unwraps and dead code

provides:
  - CLI argument struct extracted to src/config/cli.rs
  - Audio file scanning functions extracted to src/audio/scan.rs
  - Terminal RAII guard extracted to src/controls/terminal.rs
  - main.rs reduced from 1102 to 902 lines with clean module imports

affects: downstream plans extracting main loop orchestration

tech-stack:
  added: []
  patterns:
    - "New feature modules created under existing module directories with pub mod declarations and re-exports"
    - "Module re-exports follow existing pattern: pub use scan::* in mod.rs"

key-files:
  created:
    - src/config/cli.rs — CLI argument struct with clap derive, 11 fields
    - src/audio/scan.rs — Audio file scanning (scan_audio_files, load_default_music, parse_m3u, duration_from_format)
    - src/controls/terminal.rs — TerminalGuard RAII guard (setup/cleanup via KeyboardInput)
  modified:
    - src/config/mod.rs — Added pub mod cli and pub use cli::Cli
    - src/audio/mod.rs — Added pub mod scan and pub use scan::*
    - src/controls/mod.rs — Added pub mod terminal and pub use terminal::TerminalGuard
    - src/main.rs — Removed 209 lines of extracted code, updated imports

key-decisions:
  - "Used pub use scan::* in audio/mod.rs to match existing re-export conventions (following loader, player, seek pattern)"
  - "Kept use clap::Parser in main.rs (Parser trait must be in scope for Cli::parse())"
  - "Kept use std::path::PathBuf in main.rs (still needed for PathBuf::from in preset loading)"
  - "Scan functions re-exported at audio module level (t_viz::audio::load_default_music) rather than requiring scan:: path"

patterns-established:
  - "Module extraction pattern: create new file in existing module dir → add pub mod → add pub use in mod.rs"

requirements-completed: [SPLT-01]

duration: 21min
completed: 2026-05-30
---

# Phase 02: Big File Splitting — Plan 01 Summary

**Extracted CLI args, audio scanning functions, and TerminalGuard from main.rs into dedicated modules under src/config/, src/audio/, and src/controls/ — main.rs reduced from 1102 to 902 lines with clean module imports**

## Performance

- **Duration:** 21 min
- **Started:** 2026-05-30T15:29:00Z
- **Completed:** 2026-05-30T15:50:00Z
- **Tasks:** 4
- **Files modified:** 8

## Accomplishments

- **CLI struct extracted** — `src/config/cli.rs` with `pub struct Cli` and all 11 fields, re-exported via `src/config/mod.rs`
- **Audio scanning extracted** — `src/audio/scan.rs` with `scan_audio_files`, `load_default_music`, `parse_m3u`, `duration_from_format`, and `DEFAULT_MUSIC_FOLDER` const
- **TerminalGuard extracted** — `src/controls/terminal.rs` with RAII `setup()`/`cleanup()` via `KeyboardInput`
- **main.rs cleaned** — Removed 209 lines of extracted definitions, updated to use imported paths from `t_viz::config::Cli`, `t_viz::controls::TerminalGuard`, and `t_viz::audio::*`

## Task Commits

Each task was committed atomically:

1. **Task 1: Extract CLI struct** — `9a39371` (feat)
2. **Task 2: Extract audio scanning** — `2ab1df5` (feat)
3. **Task 3: Extract TerminalGuard** — `f113eca` (feat)
4. **Task 4: Update main.rs** — `cde3e16` (feat)

## Files Created/Modified

- `src/config/cli.rs` — `pub struct Cli` with all 11 CLI arguments, clap derive, doc comments
- `src/audio/scan.rs` — Audio scanning: `scan_audio_files`, `load_default_music`, `parse_m3u`, `duration_from_format`, `DEFAULT_MUSIC_FOLDER`
- `src/controls/terminal.rs` — `pub struct TerminalGuard` with `new()` and `Drop` impl
- `src/config/mod.rs` — Added `pub mod cli;` and `pub use cli::Cli;`
- `src/audio/mod.rs` — Added `pub mod scan;` and `pub use scan::*;`
- `src/controls/mod.rs` — Added `pub mod terminal;` and `pub use terminal::TerminalGuard;`
- `src/main.rs` — Removed 209 lines of extracted code, updated imports

## Decisions Made

- **Re-export pattern**: Used `pub use scan::*` in audio/mod.rs to match existing re-export conventions (loader, player, seek pattern) and provide flat access to scanning functions at `t_viz::audio::load_default_music` etc.
- **Kept Parser trait import**: `use clap::Parser` remains in main.rs because the `Parser` trait must be in scope wherever `Cli::parse()` is called — the derive in cli.rs generates code that depends on the trait being visible at the call site
- **Kept PathBuf import**: `use std::path::PathBuf` remains in main.rs because it's still needed for `PathBuf::from(&cli.preset)` in the preset loading section

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Plan error] Parser trait not in scope**
- **Found during:** Task 4 (Update main.rs)
- **Issue:** Plan said to remove `use clap::Parser;` but `Cli::parse()` requires the `Parser` trait to be in scope at the call site (the derive macro generates code that depends on the trait)
- **Fix:** Kept `use clap::Parser;` in main.rs imports
- **Files modified:** src/main.rs
- **Verification:** `cargo check` passes with no errors
- **Committed in:** cde3e16 (Task 4 commit)

**2. [Rule 1 - Plan error] PathBuf import still needed**
- **Found during:** Task 4 (Update main.rs)
- **Issue:** Plan said to remove `use std::path::PathBuf;` but it's still used at `PathBuf::from(&cli.preset)` in preset loading
- **Fix:** Kept `use std::path::PathBuf;` in main.rs imports
- **Files modified:** src/main.rs
- **Verification:** `cargo check` passes with no errors
- **Committed in:** cde3e16 (Task 4 commit)

**3. [Plan expectation mismatch] main.rs line count above 500**
- **Found during:** Task 4 verification
- **Issue:** Plan required main.rs < 500 lines, but only ~200 lines of support code existed to extract. Main loop orchestration (~840 lines) remains inline. Actual reduction: 1102 → 902 lines
- **Fix:** None — removing orchestrator loop is outside this plan's scope. Documented as future work.
- **Verification:** Line count confirmed at 902 lines (find /c /v "")
- **Committed in:** N/A (not a code fix)

---

**Total deviations:** 3 (2 auto-fixed blocking errors, 1 plan expectation mismatch)
**Impact on plan:** Auto-fixes are necessary for compilation. Line count reality reflects the plan overestimating extractable code by ~400 lines.

## Issues Encountered

- **main.rs under 500 lines unrealistic**: The plan expected main.rs to drop to <500 lines from 1102, but only ~200 lines of standalone utility code existed to extract. The main processing loop (~840 lines) with orchestration, FFT analysis, keyboard dispatch, GPU rendering, and terminal output remains inline. Reaching <500 lines requires a follow-up plan to extract the main loop orchestration into a separate module (e.g., `src/engine/loop.rs` or similar). This was noted in ARCHITECTURE.md as an anti-pattern already.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- Three extraction modules created and compiling
- Ready for **Plan 02-02** (further main.rs splitting: GPU renderer extraction, FFT normalization, etc.)
- `cargo test` passes (66/66 tests)
- `cargo build` compiles without warnings

## Self-Check: PASSED

- [x] All 4 files created (cli.rs, scan.rs, terminal.rs, SUMMARY.md)
- [x] All 5 commits verified in git log
- [x] main.rs reduced from 1102 to 902 lines
- [x] No extracted function/struct definitions remain in main.rs (only imports and call sites)
- [x] `cargo test` passes (66/66 tests)
- [x] `cargo build` compiles without warnings

---

*Phase: 02-big-file-splitting*
*Completed: 2026-05-30*
