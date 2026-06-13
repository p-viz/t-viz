# Plan 002: Eliminate per-frame heap allocation, Gaussian exp() recomputation, and effects Mutex lock

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 8b4f442..HEAD -- src/engine/frame.rs src/fft/eq_bins.rs src/engine/audio_analysis.rs`
> If any in-scope file changed, compare excerpts before proceeding.

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `8b4f442`, 2026-06-13

## Why this matters

Three independent performance issues in the hot path (60fps):
1. A `vec![0.0f32; N]` heap allocation (up to 32KB) every frame in `process_audio_frame`
2. Gaussian weights `(-k²/4).exp()` recomputed ~18K times per frame when the 7 values are mathematically constant
3. The effects Mutex is locked 60x/sec just to query `is_milkdrop` — a flag that only changes on preset switch

## Current state

- `src/engine/frame.rs:208` — `let mut read_buf = vec![0.0f32; available.min(FFT_SIZE * 2)];` (heap alloc every frame)
- `src/fft/eq_bins.rs:87` — `let gaussian = (-((offset as f32).powi(2)) / 4.0).exp();` (in inner loop, called ~512 bins × 7 offsets × 5 process() calls = 17,920 times/frame)
- `src/fft/eq_bins.rs:195` — same pattern in `LinearBinCenters::process`
- `src/engine/frame.rs:312-330` — locks `self.gpu_renderer.effects` (Mutex) every frame to query `is_milkdrop()` and `get_fft_attack_decay()`
- `src/engine/audio_analysis.rs:27-35` — `AudioAnalysisState` already has `is_milkdrop: bool` field (line 34) but it's only set during construction, not updated on preset switch

## Commands you will need

| Purpose   | Command                        | Expected on success |
|-----------|--------------------------------|---------------------|
| Build     | `cargo build`                  | exit 0              |
| Tests     | `cargo test`                   | 187+ pass           |
| Lint      | `cargo clippy --all-targets`   | exit 0, no warnings |

## Scope

**In scope**:
- `src/engine/frame.rs`
- `src/fft/eq_bins.rs`
- `src/engine/audio_analysis.rs`

**Out of scope**:
- The `EffectRegistry` cache logic
- Any changes to the wgpu renderer

## Git workflow

- Branch: `advisor/002-perf-hot-path`
- Commit per sub-fix

## Steps

### Step 1: Eliminate per-frame heap allocation

Add a `read_buf: Vec<f32>` field to `AudioAnalysisState` in `src/engine/audio_analysis.rs`, pre-allocated to `FFT_SIZE * 2` (8192 floats = 32KB).

In `AudioAnalysisState::new()`, add:
```rust
read_buf: vec![0.0f32; FFT_SIZE * 2],
```

In `src/engine/frame.rs:208`, replace:
```rust
let mut read_buf = vec![0.0f32; available.min(FFT_SIZE * 2)];
let n = self.audio.fft_consumer_pop(&mut read_buf);
```
with:
```rust
let read_len = available.min(FFT_SIZE * 2);
self.audio_analysis.read_buf[..read_len].fill(0.0);
let n = self.audio.fft_consumer_pop(&mut self.audio_analysis.read_buf[..read_len]);
let read_buf = &self.audio_analysis.read_buf[..read_len];
```

Then update the remaining code in that block to use `read_buf` as a slice reference (it already uses `read_buf[...]` indexing, so just change `let mut read_buf = vec![...]` to the pre-allocated version and adjust the `n` usage).

**Verify**: `cargo test` → all pass

### Step 2: Add Gaussian weight lookup table

In `src/fft/eq_bins.rs`, add a static lookup table near the top of the file (after imports):

```rust
/// Pre-computed Gaussian weights for offset in -3..=3: exp(-k^2 / 4.0)
const GAUSSIAN_WEIGHTS: [f32; 7] = [
    (-9.0_f32 / 4.0).exp(),  // offset -3
    (-4.0_f32 / 4.0).exp(),  // offset -2
    (-1.0_f32 / 4.0).exp(),  // offset -1
    1.0,                      // offset  0
    (-1.0_f32 / 4.0).exp(),  // offset  1
    (-4.0_f32 / 4.0).exp(),  // offset  2
    (-9.0_f32 / 4.0).exp(),  // offset  3
];
```

Then in `EqBinCenters::process()` at line 87, replace:
```rust
let gaussian = (-((offset as f32).powi(2)) / 4.0).exp();
```
with:
```rust
let gaussian = GAUSSIAN_WEIGHTS[(offset + 3) as usize];
```

Do the same in `LinearBinCenters::process()` at line 195 (same pattern).

**Verify**: `cargo test` → all pass

### Step 3: Cache is_milkdrop and fft_attack/decay to avoid per-frame Mutex lock

In `src/engine/audio_analysis.rs`, add fields to `AudioAnalysisState`:
```rust
pub(crate) fft_attack: f32,
pub(crate) fft_decay: f32,
```

Initialize them to `0.15` (the default) in `new()`.

In `src/engine/frame.rs`, replace lines 312-330 (the Mutex lock block) with reads from the cached values:
```rust
let fft_attack = self.audio_analysis.fft_attack;
let fft_decay = self.audio_analysis.fft_decay;
let is_milkdrop = self.audio_analysis.is_milkdrop;
```

Then add a method to `AudioAnalysisState` (or update in `frame.rs`) that refreshes these cached values when the preset changes. Find where `activate_effect` or preset switching happens (search for `current_preset` changes in `app.rs` or `frame.rs`) and add:
```rust
self.audio_analysis.is_milkdrop = effect.is_milkdrop();
let (a, d) = effect.get_fft_attack_decay();
self.audio_analysis.fft_attack = a;
self.audio_analysis.fft_decay = d;
```

The simplest approach: in `src/engine/frame.rs`, at the top of `process_audio_frame`, check if `self.gpu_renderer.effects` has been updated (the existing `effects_dirty` flag in `TransientState` could serve this purpose, or check if the active preset index changed). If updated, lock the Mutex once, read the values, cache them, and clear the dirty flag. For the initial implementation, you can lock the Mutex once at startup and cache, then re-cache when `effects_dirty` is true.

**Verify**: `cargo test` → all pass; `cargo clippy --all-targets` → exit 0

### Step 4: Verify all three changes

```
cargo test && cargo clippy --all-targets
```
Expected: all tests pass, no clippy warnings.

## Test plan

- No new unit tests needed — all three changes are mechanical refactors
- Existing tests cover the affected code paths

## Done criteria

- [ ] `vec![0.0f32; N]` no longer appears in `src/engine/frame.rs`
- [ ] `GAUSSIAN_WEIGHTS` table exists and is used in both `EqBinCenters::process` and `LinearBinCenters::process`
- [ ] `fft_attack`, `fft_decay` fields exist in `AudioAnalysisState` and are read instead of locking effects Mutex per frame
- [ ] `cargo test` exits 0
- [ ] `cargo clippy --all-targets` exits 0

## STOP conditions

- The code at the locations doesn't match the excerpts
- A step's verification fails twice
- The fix requires touching files outside scope
