# Plan 015: Replace GPU readback busy-wait spin loop with yield strategy

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 83f0c46..HEAD -- src/renderer/gpu.rs`
> If `gpu.rs` changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: M
- **Risk**: MED
- **Depends on**: none
- **Category**: performance
- **Planned at**: commit `83f0c46`, 2026-06-11

## Why this matters

`readback_pixels()` at `gpu.rs:763-775` busy-waits for GPU readback with a tight spin loop of up to 100 iterations calling `device.poll(Maintain::Wait)` + `thread::yield_now()`. Each `Wait` poll blocks the CPU until the GPU processes the frame — for a typical frame time of ~2ms at 60fps, this adds 1-16ms of CPU stall waiting for the GPU to finish mapping. If the unmap doesn't complete in 100 attempts (rare but possible on high-latency GPU operations), the function returns `Err(GpuError::NotReady)` and the frame is dropped entirely.

## Current state

`src/renderer/gpu.rs:763-776`:

```rust
pub fn readback_pixels(&mut self, dest: &mut [u8]) -> Result<(), GpuError> {
    let read_idx = 1 - self.current_write_buffer_idx;
    
    let mut attempts = 0;
    while self.mapped_flags[read_idx].load(Ordering::SeqCst) == BUFFER_STATE_MAPPING && attempts < 100 {
        self.device.poll(wgpu::Maintain::Wait);
        std::thread::yield_now();
        attempts += 1;
    }

    if self.mapped_flags[read_idx].load(Ordering::SeqCst) != BUFFER_STATE_MAPPED {
        self.current_write_buffer_idx = 1 - self.current_write_buffer_idx;
        return Err(GpuError::NotReady);
    }
    // ...
}
```

The issue: `device.poll(Maintain::Wait)` blocks indefinitely until the GPU catches up, but it's called in a loop with `yield_now()` which adds a scheduling overhead. `Maintain::Wait` already waits for the GPU — the loop is redundant. The callback-based `map_async` approach (lines 744-760) is already used for the async mapping — the problem is that `readback_pixels` polls synchronously after the mapping.

## Steps

### Step 1: Replace the busy-wait loop with a single blocking poll

The `map_async` callback (lines 744-760) writes `BUFFER_STATE_MAPPED` to `mapped_flags[read_idx]`. The spin loop polls until this flag is set. Since `Maintain::Wait` blocks until the GPU completes pending work, a single call is sufficient — the flag will be set when `map_async`'s callback fires during the poll.

Replace lines 766-771:

```rust
let mut attempts = 0;
while self.mapped_flags[read_idx].load(Ordering::SeqCst) == BUFFER_STATE_MAPPING && attempts < 100 {
    self.device.poll(wgpu::Maintain::Wait);
    std::thread::yield_now();
    attempts += 1;
}
```

With a single blocking poll:

```rust
// Wait for the GPU to complete the mapping. device.poll(Maintain::Wait) processes
// asynchronous mapping callbacks. A single call is sufficient.
if self.mapped_flags[read_idx].load(Ordering::SeqCst) == BUFFER_STATE_MAPPING {
    self.device.poll(wgpu::Maintain::Wait);
}
```

This eliminates the spin loop and the `yield_now()` overhead, while keeping the same semantics — after the single `device.poll()`, the flag should be `BUFFER_STATE_MAPPED` or `BUFFER_STATE_UNMAPPED`. The `attempts` counter and `GpuError::NotReady` fallback are preserved in the existing check immediately below (line 773).

**Verify**: `cargo check` exits 0. Note: this change depends on the GPU's callback processing order; there's a theoretical case where `poll()` returns without firing the callback on some drivers. If this becomes an issue, fall back to a small bounded retry (3 attempts with `Maintain::Poll` instead of `Maintain::Wait`).

### Step 2: Run test suite

**Verify**: `cargo test` exits 0. The existing `test_gpu_renderer_async_readback` test in `gpu.rs` exercises the readback path.

## Test plan

The existing `test_gpu_renderer_async_readback` test verifies that readback completes. It creates a `GpuRenderer`, writes pixels, begins readback, maps, and reads back — the full pipeline. If this test passes, the readback loop change is safe.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `grep -n 'while.*mapped_flags.*attempts' src/renderer/gpu.rs` returns zero matches (the spin loop is gone)
- [ ] `grep -n 'thread::yield_now' src/renderer/gpu.rs` returns zero matches (the yield is gone)
- [ ] No files outside `src/renderer/gpu.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- `test_gpu_renderer_async_readback` fails — this indicates the simplified polling doesn't work on the current GPU driver. If this happens, revert to a bounded retry: `for _ in 0..3 { if mapped { break; } device.poll(Maintain::Poll); }`.
- Any other test fails that was passing before.

## Maintenance notes

- If a future wgpu version changes the mapping callback delivery semantics (e.g., requires explicit `poll()` before callbacks fire), this polling approach may need adjustment.
- The `GpuError::NotReady` path at line 775 is still reachable if the flag is `BUFFER_STATE_UNMAPPED` — that means the buffer was unmapped between mapping and readback, which is a different error than "mapping not complete."