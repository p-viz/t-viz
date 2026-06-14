# Plan 005: Merge GPU command submissions (render + readback)

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/renderer/gpu.rs src/engine/frame.rs`

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-06-14

## Why this matters

Every frame submits two separate GPU command buffers: one for rendering (`gpu.rs:867`) and one for readback (`frame.rs:575-578`). Each `queue.submit()` involves driver-level command buffer submission and a CPU-GPU synchronization point. Merging them into a single submission eliminates the second driver overhead and avoids a pipeline bubble between the two submits.

## Current state

- `src/renderer/gpu.rs:867` — `self.queue.submit(std::iter::once(encoder.finish()))` — render submit
- `src/engine/frame.rs:567-579` — creates a second encoder, calls `begin_readback()`, and submits separately
- `src/renderer/gpu.rs:902-918` — `begin_readback()` records a texture-to-buffer copy into an encoder

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/renderer/gpu.rs` — modify `render_frame()` to include readback copy, return encoder instead of submitting
- `src/engine/frame.rs` — remove separate readback encoder/submission

**Out of scope**:
- Readback buffer management (double-buffering scheme)
- The `readback_pixels()` method

## Steps

### Step 1: Modify render_frame() to record readback copy before submitting

At the end of `render_frame()`, after the existing `self.queue.submit()` at line 867, instead of submitting immediately, record the readback copy into the same encoder. Change `render_frame()` to also call `begin_readback()` before submitting.

The simplest approach: pass `&mut encoder` to `begin_readback()` before the final submit, then submit once.

Modify `render_frame()` signature to accept an optional readback flag, or always include the readback copy when the readback buffers are available.

**Verify**: `cargo check` → exit 0

### Step 2: Remove the separate readback encoder from downsample_and_output()

In `frame.rs:567-579`, remove:
- The `readback_encoder` creation
- The `self.gpu_renderer.begin_readback(&mut readback_encoder)` call
- The `self.gpu_renderer.queue.submit(...)` call

The readback copy is now part of the render submission.

**Verify**: `cargo check` → exit 0

### Step 3: Verify readback still works

The `map_current_write_buffer()` call at `frame.rs:579` must happen after the merged submit. Ensure the flow is:
1. `render_frame()` — records all GPU commands including readback copy, submits once
2. `map_current_write_buffer()` — maps the buffer for CPU read
3. `readback_pixels()` — reads the mapped buffer

**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: run with audio, verify the visualizer renders correctly (readback is working)

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -c "queue.submit" src/renderer/gpu.rs src/engine/frame.rs` — total count is 1 (was 2)
- [ ] `plans/README.md` status row updated

## STOP conditions

- The readback encoder must be submitted before `map_current_write_buffer()` — if merging causes the mapping to happen before the copy is complete, STOP and report.
- `render_frame()` cannot access readback state — STOP and report.

## Maintenance notes

- If triple-buffered readback is added later (finding #8 in the full audit), the merged submission pattern still works — just cycle through 3 buffers.
