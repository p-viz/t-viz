# Plan 013: Merge redundant bin-processing passes

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/engine/frame.rs src/fft/eq_bins.rs`

## Status

- **Priority**: P3
- **Effort**: M
- **Risk**: MED
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14
- **Done at**: 2026-06-14

## Why this matters

Every frame, 5 separate calls to `EqBinCenters::process()` or `LinearBinCenters::process()` iterate 512 bins with Gaussian-weighted averaging (`frame.rs:343-412`). The left/right linear and left/right milkdrop passes share the same input spectrum and bin centers but use different smoothing parameters — the Gaussian averaging (the expensive part) is duplicated 4 times.

## Current state

- `src/engine/frame.rs:343-354` — eq_centers process (mono, unique)
- `src/engine/frame.rs:356-369` — left_linear process
- `src/engine/frame.rs:370-383` — right_linear process
- `src/engine/frame.rs:385-398` — left_milkdrop process
- `src/engine/frame.rs:399-412` — right_milkdrop process
- Each `process()` call does: iterate 512 bins, for each bin iterate 7 raw spectrum values, apply Gaussian weight, compute magnitude, apply smoothing (attack/decay), compute rolling max

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/engine/frame.rs` — restructure bin processing to share Gaussian computation
- `src/fft/eq_bins.rs` — potentially add a `process_batch()` method or refactor `process()` to separate Gaussian averaging from smoothing

**Out of scope**:
- Changes to the bin center definitions
- Changes to the smoothing coefficients

## Steps

### Step 1: Analyze the process() method to understand what can be shared

Read `src/fft/eq_bins.rs` to understand the `process()` method. The key shared computation is:
- For each of 512 EQ bins: iterate 7 raw spectrum values, compute Gaussian-weighted magnitude
- This is identical for left_linear, right_linear, left_milkdrop, right_milkdrop

The differing parts are:
- Smoothing coefficients (attack/decay)
- Gain multiplier
- Whether it's stereo (left/right) or mono
- Rolling max parameters

**Verify**: Read the file and confirm the analysis.

### Step 2: Add a method that computes Gaussian magnitudes without smoothing

Add a method like `compute_gaussian_magnitudes(spectrum, sample_rate) -> [f32; 512]` that does only the Gaussian-weighted averaging part, returning raw magnitudes before smoothing.

**Verify**: `cargo check` → exit 0

### Step 3: Apply smoothing separately for each output array

After computing magnitudes once per spectrum (left and right), apply the four different smoothing configs to produce the four output arrays:

```rust
let left_magnitudes = eq_centers.compute_gaussian_magnitudes(&left_spectrum, sample_rate);
let right_magnitudes = eq_centers.compute_gaussian_magnitudes(&right_spectrum, sample_rate);

let left_linear = apply_smoothing(&left_magnitudes, &mut prev_linear_l, 0.35, 0.35, ...);
let right_linear = apply_smoothing(&right_magnitudes, &mut prev_linear_r, 0.35, 0.35, ...);
let left_milkdrop = apply_smoothing(&left_magnitudes, &mut prev_milkdrop_l, attack_coeff, decay_coeff, ...);
let right_milkdrop = apply_smoothing(&right_magnitudes, &mut prev_milkdrop_r, attack_coeff, decay_coeff, ...);
```

This reduces 4 passes over the spectrum to 2 (left + right), each followed by cheap smoothing.

**Verify**: `cargo check` → exit 0

### Step 4: Verify correctness

Run the existing tests. If no tests cover bin processing, manually compare output values before and after the refactor by adding temporary debug logging.

**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Existing tests in `src/fft/` should cover bin processing

## Done criteria

- [x] `cargo check` exits 0
- [x] `cargo test` exits 0
- [x] `cargo clippy -- -D warnings` exits 0
- [x] The number of `process()` calls in `frame.rs` is reduced from 5 to 3 (eq + left + right)
- [x] `plans/README.md` status row updated

## STOP conditions

- The Gaussian magnitudes differ between linear and milkdrop processing (different bin centers) — STOP and report; this means they cannot share the computation.
- Smoothing behavior changes — the output values must be identical to the original.

## Maintenance notes

- If new bin processing modes are added, they should use the shared Gaussian computation.
- The smoothing parameters are per-mode and should be easy to extend.
