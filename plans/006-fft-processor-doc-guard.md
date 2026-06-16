# Plan 006: Add documentation guard to FFTProcessor API

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/fft/processor.rs`
> If the file changed, verify lines 58–108 still match the excerpt below; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

`FFTProcessor::process()` at `src/fft/processor.rs:65` returns `&[Complex<f32>]` — a reference into a pre-allocated internal buffer that is overwritten on the next call. The caller at `frame.rs:317-329` does correctly copy the result between two successive calls, but the API carries no documentation or type-level guard. Any new caller who keeps the reference alive across a second `process()` call silently reads wrong data. This is a maintenance hazard that will eventually cause a subtle spectrum-analysis bug.

## Current state

`src/fft/processor.rs`, lines 58–108:
```rust
/// Process audio samples and return the frequency spectrum.
///
/// Applies Hann window to samples, executes real-to-complex FFT.
/// Uses pre-allocated buffers — no allocations in this method.
///
/// If `samples.len()` is less than `fft_size`, the remaining samples
/// are zero-padded. Returns empty slice if samples is empty.
pub fn process(&mut self, samples: &[f32]) -> &[Complex<f32>] {
    if samples.is_empty() {
        return &[];
    }
    // ... reuses self.spectrum_buffer ...
    self.spectrum_buffer
        .as_ref()
        .expect("Spectrum buffer not initialized")
        .as_slice()
}
```

The current callers (`frame.rs:317-329`):
```rust
let left_spectrum_ref = self.audio_analysis.fft_processor.process(&left_samples);
// ... copy to left_spectrum immediately ...
self.audio_analysis.left_spectrum[..copy_len_l]
    .copy_from_slice(&left_spectrum_ref[..copy_len_l]);

let right_spectrum_ref = self.audio_analysis.fft_processor.process(&right_samples);
// ... copy to right_spectrum immediately ...
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |

## Scope

**In scope**:
- `src/fft/processor.rs` — add a doc comment to `process()` warning about invalidation on next call

**Out of scope**:
- Changing the return type from `&[Complex<f32>]` to `Vec<Complex<f32>>` (a heap copy each call — adds allocation overhead at 60fps)
- Adding compile-time guards or lifetime annotations
- Changing any caller code

## Git workflow

- Branch: `advisor/006-fft-processor-doc-guard`
- Commit message style: `docs: document that FFTProcessor::process() return is invalidated on next call`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Update the doc comment on `process()`

In `src/fft/processor.rs`, update the doc comment on `process()` (lines 58–64) to include a warning:

```rust
/// Process audio samples and return the frequency spectrum.
///
/// Applies Hann window to samples, executes real-to-complex FFT.
/// Uses pre-allocated buffers — no allocations in this method.
///
/// If `samples.len()` is less than `fft_size`, the remaining samples
/// are zero-padded. Returns empty slice if samples is empty.
///
/// **Important**: The returned `&[Complex<f32>]` borrows from an internal
/// pre-allocated buffer that is overwritten on the next call to `process()`.
/// You must consume or copy the result before calling `process()` again.
```

**Verify**: `grep -A12 "/// Process audio samples" src/fft/processor.rs` shows the new warning text.

### Step 2: Build and test

```
cargo check
cargo test
```
→ Both exit 0.

## Test plan

No new tests — documentation only. Run `cargo test` to confirm no regression.

## Done criteria

- [ ] The doc comment on `FFTProcessor::process()` in `processor.rs` warns that the returned slice is invalidated on the next call
- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] No files outside `src/fft/processor.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The `process()` method signature or location does not match the excerpts above
- `cargo check` or `cargo test` fails

## Maintenance notes

If a future refactor changes `process()` to return a `Vec<Complex<f32>>` (a heap-allocated copy), this doc comment should be updated again. The two callers at `frame.rs:317` and `frame.rs:324` are the only consumers; any new caller should be reviewed for this invalidation behavior.