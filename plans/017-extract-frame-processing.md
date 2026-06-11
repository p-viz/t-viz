# Plan 017: Extract frame processing from monolithic `app.rs` into focused modules

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat cf937ae..HEAD -- src/engine/app.rs src/engine/`
> If `app.rs` or the engine module changed since this plan was written, compare
> the "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.
>
> **Prerequisite**: Plan 016 must be DONE before executing this plan. Run
> `cargo test` and confirm at least 10 new tests pass beyond the baseline 125.

## Status

- **Priority**: P2
- **Effort**: L
- **Risk**: HIGH
- **Depends on**: 016
- **Category**: architecture
- **Planned at**: commit `cf937ae`, 2026-06-11

## Why this matters

`src/engine/app.rs` is ~1209 lines containing: initialization, CLI parsing, preset loading, the main loop, audio processing, FFT processing, feature extraction, GPU render calls, terminal output, keyboard input handling, state management, and hot-reload coordination. This monolithic design means:
- No single function is independently testable
- A change to frame rendering risks breaking init code
- The file is a churn magnet — every feature touches it

## Current state

`src/engine/app.rs:1128-1209` — `run_loop()` is an 80-line loop that includes all frame work inline:

```rust
fn run_loop(&mut self) {
    // trigger_prefetch, last_frame setup
    loop {
        // delta time, state advance, timer decrements
        // keyboard polling
        // audio processing (process_audio_frame)
        // FFT processing
        // effect compilation and update
        // GPU render (render_frame)
        // readback and downsample
        // terminal output
        // frame pacing
    }
}
```

## Scope

**In scope**:
- `src/engine/app.rs` — extract frame processing into `src/engine/frame.rs`
- `src/engine/frame.rs` — new file: `process_frame()` function
- `src/engine/mod.rs` — update module exports

**Out of scope**:
- `src/vis/dynamic_effect.rs` — separate refactoring (Plan 018)
- `src/renderer/gpu.rs` — already reasonably scoped
- Any other files

## Steps

### Step 1: Create `src/engine/frame.rs`

Define a `FrameContext` struct and a `process_frame` function.

### Step 2: Move frame body from `run_loop()` into `process_frame()`

The `run_loop()` method delegates to `process_frame()` which takes a `FrameContext`. This leaves `run_loop()` with only the `loop` structure, delta time calculation, and frame pacing.

### Step 3: Move related helper functions

Move `process_audio_frame()`, `downsample_and_output()`, and `decrement_hot_reload_timer()` into `frame.rs` if they're only used by the frame pipeline.

### Step 4: Run test suite

**Verify**: `cargo test` exits 0.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `src/engine/frame.rs` exists
- [ ] `app.rs` is at least 200 lines shorter than before
- [ ] `run_loop()` only contains the loop structure — all frame logic is delegated

## STOP conditions

- `cargo test` reports fewer passing tests than before
- Circular import between `frame.rs` and other engine modules