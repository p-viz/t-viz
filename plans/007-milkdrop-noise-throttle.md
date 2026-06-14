# Plan 007: Throttle MilkDrop noise texture uploads

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/vis/milkdrop_effect.rs`

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: MED
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14

## Why this matters

Every frame, `MilkDropEffect::update()` writes ~896KB of CPU-generated pixel data to GPU textures — 3× (256×256×4) for spectrum noise + 1× (1024×32×4) for volume atlas (`milkdrop_effect.rs:915-919`). At 60fps this is 53.8MB/sec of CPU→GPU upload with CPU-side pixel generation in nested loops. This dominates the `update()` cost for MilkDrop presets. The noise data depends on FFT bins, which change at audio rate (~43/sec), not at frame rate (60/sec). Updating every 4th frame would reduce the cost by 4× with no perceptible visual difference.

## Current state

- `src/vis/milkdrop_effect.rs:915-919` — unconditional noise texture writes every `update()` call
- `src/vis/milkdrop_effect.rs:901-912` — first-frame initialization block (separate from the per-frame writes)
- The `write_spectrum_noise_2d()` and `write_spectrum_noise_volume_atlas()` methods generate pixel data in CPU loops and upload via `queue.write_texture()`

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/vis/milkdrop_effect.rs` — add frame counter, throttle noise uploads

**Out of scope**:
- The noise generation algorithms themselves
- Other texture upload paths

## Steps

### Step 1: Add a frame counter field to MilkDropEffect

Add `noise_update_counter: u32` to `MilkDropEffect`, initialized to 0 in `new()`.

**Verify**: `cargo check` → exit 0

### Step 2: Throttle noise texture writes to every N frames

Replace the unconditional writes at `milkdrop_effect.rs:915-919` with:

```rust
self.noise_update_counter = self.noise_update_counter.wrapping_add(1);
if self.noise_update_counter % 4 == 0 {
    if let Some(ref nt) = self.noise_textures {
        Self::write_spectrum_noise_2d(queue, &nt.lq.0, 256, 256, &features.bins);
        Self::write_spectrum_noise_2d(queue, &nt.mq.0, 256, 256, &features.bins);
        Self::write_spectrum_noise_2d(queue, &nt.hq.0, 256, 256, &features.bins);
        Self::write_spectrum_noise_volume_atlas(queue, &nt.vol_hq.0, 32, 32, &features.bins);
    }
}
```

**Verify**: `cargo check` → exit 0
**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: run with a MilkDrop preset — visual noise patterns should look the same (updates are smooth enough at 15fps)

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -c "write_spectrum_noise" src/vis/milkdrop_effect.rs` — still 4 calls, but guarded by counter
- [ ] `plans/README.md` status row updated

## STOP conditions

- Noise textures look jarring or stutter — the throttle interval is too aggressive. Try `% 2` instead.
- The counter overflows and causes issues — use `wrapping_add`.

## Maintenance notes

- If the noise update interval is made configurable, store it as a field instead of hardcoding `% 4`.
- The volume atlas has different dimensions (32×32) but the same throttle applies.
