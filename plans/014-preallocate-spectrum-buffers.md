# Plan 014: Pre-allocate per-frame spectrum buffers to avoid heap churn

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 83f0c46..HEAD -- src/engine/app.rs`
> If `app.rs` changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: performance
- **Planned at**: commit `83f0c46`, 2026-06-11

## Why this matters

Every frame, `left_spectrum` and `right_spectrum` are heap-allocated via `vec![...]` at `app.rs:801-809`. Each is `Complex<f32>[FFT_SIZE/2 + 1]` = 4096/2 + 1 = 2049 elements = 16KB per vec = 32KB total per frame. At 60fps that's ~2MB/s of heap churn. These buffers are only used inside `process_audio_frame()` — they can be pre-allocated once in the `VisualizerApp` struct and reused every frame, eliminating all heap activity.

## Current state

`src/engine/app.rs:801-809`:

```rust
let mut left_spectrum = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
let left_spectrum_ref = self.fft_processor.process(&left_samples);
let copy_len_l = left_spectrum_ref.len().min(left_spectrum.len());
left_spectrum[..copy_len_l].copy_from_slice(&left_spectrum_ref[..copy_len_l]);

let mut right_spectrum = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
let right_spectrum_ref = self.fft_processor.process(&right_samples);
let copy_len_r = right_spectrum_ref.len().min(right_spectrum.len());
right_spectrum[..copy_len_r].copy_from_slice(&right_spectrum_ref[..copy_len_r]);
```

These are used at lines 811-815 (adding left+right into `self.spectrum_copy`) and at lines 859-902 (passed to bin computation).

The `FFT_SIZE` is a compile-time constant (`src/fft/eq_bins.rs:10`, value 4096), so the buffer size is known at compile time.

## Steps

### Step 1: Add pre-allocated buffers as fields on `VisualizerApp`

In `src/engine/app.rs`, find the `VisualizerApp` struct definition (likely near the top of `impl VisualizerApp`) and add two new fields:

```rust
left_spectrum: Vec<rustfft::num_complex::Complex<f32>>,
right_spectrum: Vec<rustfft::num_complex::Complex<f32>>,
```

Initialize them in the constructor (wherever `self.spectrum_copy` is initialized, around line 170):

```rust
let spectrum_copy = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
let left_spectrum = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
let right_spectrum = vec![rustfft::num_complex::Complex::default(); FFT_SIZE / 2 + 1];
```

**Verify**: `cargo check` — may fail until step 2 is done.

### Step 2: Replace the per-frame allocation with in-place copy

In `process_audio_frame()` at lines 801-809, replace:

```rust
let mut left_spectrum = vec![...; FFT_SIZE / 2 + 1];
let left_spectrum_ref = ...;
let copy_len_l = left_spectrum_ref.len().min(left_spectrum.len());
left_spectrum[..copy_len_l].copy_from_slice(&left_spectrum_ref[..copy_len_l]);

let mut right_spectrum = vec![...; FFT_SIZE / 2 + 1];
let right_spectrum_ref = ...;
let copy_len_r = right_spectrum_ref.len().min(right_spectrum.len());
right_spectrum[..copy_len_r].copy_from_slice(&right_spectrum_ref[..copy_len_r]);
```

With direct copy into `self.left_spectrum` / `self.right_spectrum`:

```rust
let left_spectrum_ref = self.fft_processor.process(&left_samples);
let copy_len_l = left_spectrum_ref.len().min(self.left_spectrum.len());
self.left_spectrum[..copy_len_l].copy_from_slice(&left_spectrum_ref[..copy_len_l]);

let right_spectrum_ref = self.fft_processor.process(&right_samples);
let copy_len_r = right_spectrum_ref.len().min(self.right_spectrum.len());
self.right_spectrum[..copy_len_r].copy_from_slice(&right_spectrum_ref[..copy_len_r]);
```

Then update all references to `left_spectrum` / `right_spectrum` in the remainder of the function (the for-loop at line 811, the bin computation calls at lines 859-902) to use `&self.left_spectrum` / `&self.right_spectrum`.

**Verify**: `cargo check` exits 0.

### Step 3: Run test suite

**Verify**: `cargo test` exits 0.

## Test plan

The existing audio processing tests (`fft::eq_bins::tests::test_linear_bin_centers_process`, `fft::processor::tests::test_fft_processor_borrowed_spectrum`) verify that the FFT pipeline works correctly. The `app.rs` doesn't have unit tests for `process_audio_frame` — run the full suite to catch any issues.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `grep -n 'let mut left_spectrum = vec!\[.*Complex' src/engine/app.rs` returns zero matches (no heap allocation for left spectrum)
- [ ] `grep -n 'let mut right_spectrum = vec!\[.*Complex' src/engine/app.rs` returns zero matches (no heap allocation for right spectrum)
- [ ] `left_spectrum` and `right_spectrum` fields exist on `VisualizerApp`
- [ ] No files outside `src/engine/app.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- Any test fails that was passing before.
- The `process_audio_frame` method signature changes (the plan doesn't change it, but verify).
- The `FFT_SIZE` constant is no longer `FFT_SIZE / 2 + 1` (check the current value).

## Maintenance notes

- If `FFT_SIZE` ever becomes dynamic (non-const), the pre-allocation needs to handle resize in the constructor or via a `resize()` call on the vectors.
- These buffers are read-only after initialization (only copied into, not re-allocated), so they are safe to borrow as `&self.left_spectrum`.