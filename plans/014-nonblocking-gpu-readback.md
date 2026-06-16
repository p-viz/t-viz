# Plan 014: Non-blocking GPU readback polling

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/renderer/gpu.rs src/engine/frame.rs`
> If either file changed, verify `readback_pixels` at `gpu.rs:1166` matches the
> excerpt below; on a mismatch, treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: MED
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

`readback_pixels()` at `src/renderer/gpu.rs:1178-1188` enters a tight blocking loop when no readback buffer is ready:

```rust
while self.mapped_flags[oldest_idx].load(Ordering::SeqCst) != BUFFER_STATE_MAPPED {
    let _ = self.device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
}
```

This blocks the entire main loop (audio, FFT, input, rendering) until the GPU finishes mapping the buffer. At 60fps, this means any GPU frame that takes slightly longer than the deadline stalls everything with no fallback — the NotReady path at `frame.rs:606` is never taken because the blocking poll will not return until ready.

## Current state

`src/renderer/gpu.rs`, lines 1153–1219:

```rust
pub fn advance_readback_cycle(&mut self) {
    let _ = self.device.poll(wgpu::PollType::Poll);  // non-blocking poll
    // check all 3 buffers for MAPPED state
    for i in 0..3 {
        if self.mapped_flags[i].load(Ordering::SeqCst) == BUFFER_STATE_MAPPED {
            self.readback_ready_idx = Some(i);
            break;
        }
    }
    self.current_write_buffer_idx = (self.current_write_buffer_idx + 1) % 3;
}

pub fn readback_pixels(&mut self, dest: &mut [u8]) -> Result<(), GpuError> {
    let _ = self.device.poll(wgpu::PollType::Poll);

    // ... check for ready buffer ...
    if self.readback_ready_idx.is_none() {
        // ... scan for MAPPED ...
    }

    if self.readback_ready_idx.is_none() {
        let oldest_idx = self.current_write_buffer_idx;
        if self.mapped_flags[oldest_idx].load(Ordering::SeqCst) == BUFFER_STATE_MAPPING {
            while self.mapped_flags[oldest_idx].load(Ordering::SeqCst) != BUFFER_STATE_MAPPED {
                let _ = self.device.poll(wgpu::PollType::Wait {  // BLOCKING
                    submission_index: None,
                    timeout: None,
                });
            }
            self.readback_ready_idx = Some(oldest_idx);
        }
    }
    // ... process ready buffer ...
}
```

The caller at `frame.rs:601-611` expects `GpuError::NotReady` as a valid fallback:
```rust
if rendered_new_frame {
    match self.gpu_renderer.readback_pixels(&mut self.pixel_buffer) {
        Ok(()) => { readback_ok = true; }
        Err(GpuError::NotReady) => {}  // expected: skip this frame
        Err(e) => { tracing::error!("GPU readback error: {:?}", e); }
    }
}
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all pass            |

## Scope

**In scope**:
- `src/renderer/gpu.rs` — replace the blocking `while`/`PollType::Wait` with a non-blocking poll that returns `NotReady` instead of blocking
- `src/engine/frame.rs` — verify the caller handles `NotReady` correctly (it already does)

**Out of scope**:
- Changing the triple-buffer architecture
- Changing how `advance_readback_cycle` works
- Adding GPU fences or semaphores

## Git workflow

- Branch: `advisor/014-nonblocking-gpu-readback`
- Commit message style: `perf: replace blocking GPU poll with non-blocking drop-frame path`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Replace the blocking `while` loop with a non-blocking poll

In `readback_pixels()`, replace lines 1178-1188:

```rust
if self.readback_ready_idx.is_none() {
    let oldest_idx = self.current_write_buffer_idx;
    if self.mapped_flags[oldest_idx].load(Ordering::SeqCst) == BUFFER_STATE_MAPPING {
        // Non-blocking: one poll attempt, then return NotReady if still mapping
        let _ = self.device.poll(wgpu::PollType::Poll);
        if self.mapped_flags[oldest_idx].load(Ordering::SeqCst) == BUFFER_STATE_MAPPED {
            self.readback_ready_idx = Some(oldest_idx);
        }
    }
}
```

Also add a check: even if the above doesn't find a ready buffer, do one final non-blocking poll + scan before returning NotReady:

```rust
if self.readback_ready_idx.is_none() {
    let _ = self.device.poll(wgpu::PollType::Poll);
    for i in 0..3 {
        if self.mapped_flags[i].load(Ordering::SeqCst) == BUFFER_STATE_MAPPED {
            self.readback_ready_idx = Some(i);
            break;
        }
    }
}

if self.readback_ready_idx.is_none() {
    return Err(GpuError::NotReady);  // skip this frame
}
```

**Verify**: `grep -A10 "if self.readback_ready_idx.is_none" src/renderer/gpu.rs` shows no `PollType::Wait` or `while` loop.

### Step 2: Verify `PollType::Wait` is no longer used in readback

**Verify**: `grep "PollType::Wait" src/renderer/gpu.rs` returns no matches (may still appear in test code — that's fine, tests can use blocking poll).

### Step 3: Build and test

```
cargo check
cargo test
```
→ Both exit 0.

## Test plan

The existing GPU test `test_gpu_renderer_async_readback` (`gpu.rs:1329`) exercises the readback path. Run:
```
cargo test
```
→ All pass. On headless CI, the tests skip as before (from plan 009).

Manual test (with GPU): Run the application and check that:
- Visualization runs at full frame rate
- Dropped frames don't cause visual tearing (they reuse the last good pixel buffer)
- No `GPU readback error` messages appear in logs

## Done criteria

- [ ] `readback_pixels()` has no `PollType::Wait` or blocking `while` loop
- [ ] `readback_pixels()` returns `Err(GpuError::NotReady)` when no buffer is ready after a non-blocking poll
- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] No files outside `src/renderer/gpu.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The `readback_pixels` function doesn't match the excerpt above
- The caller at `frame.rs:601-611` has changed and no longer handles `NotReady` (it must match on `GpuError::NotReady`)
- `cargo test` fails — particularly the `test_gpu_renderer_async_readback` test which directly tests this path

## Maintenance notes

Dropping a frame means the transport layer re-outputs the previous frame's pixel data (since `downsample_and_output` at `frame.rs:598-619` uses the old `pixel_buffer` content when `readback_pixels` returns `NotReady`). This causes a 1-frame visual stutter — far better than blocking the main loop. If the triple-buffer ring ever has more buffers, the polling strategy should be revisited.