# Plan 019: Extract AudioAnalysisState from VisualizerApp

## Status

- **Priority**: P1
- **Effort**: L
- **Risk**: LOW
- **Depends on**: none
- **Category**: arch
- **Finding**: #27

## Why this matters

`VisualizerApp` has 38 fields. 26 of them are FFT/MilkDrop analysis state
used exclusively in `process_audio_frame()` after initialization. They form
a natural `AudioAnalysisState` struct. Extracting it:
- Reduces VisualizerApp from 38 to 12 fields
- Makes `process_audio_frame` testable in isolation
- Groups related state with clear ownership

## Current state

The 26 fields to extract (all `pub(crate)`, initialized in `new()`, used
only in `frame.rs::process_audio_frame()`):

```
fft_processor, spectrum_copy, left_spectrum, right_spectrum,
current_sample_rate, band_config, beat_detector,
eq_centers, linear_centers,
prev_eq_bins, eq_rolling_max,
prev_linear_bins_l, prev_linear_bins_r, linear_rolling_max_l, linear_rolling_max_r,
prev_milkdrop_bins_l, prev_milkdrop_bins_r, milkdrop_rolling_max_l, milkdrop_rolling_max_r,
milkdrop_bass_avg, milkdrop_mid_avg, milkdrop_treble_avg,
milkdrop_bass_long_avg, milkdrop_mid_long_avg, milkdrop_treble_long_avg,
milkdrop_frame_count
```

Plus `is_milkdrop` (bridges process_audio_frame → render_frame).

## Scope

**In scope**:
- New file: `src/engine/audio_analysis.rs` — define `AudioAnalysisState`
- `src/engine/app.rs` — replace 26 fields with `audio_analysis: AudioAnalysisState`
- `src/engine/frame.rs` — access fields via `self.audio_analysis.X`
- `src/engine/mod.rs` — add `pub mod audio_analysis;`

**Out of scope**:
- Extracting other field groups (CLI, GPU, transport)
- Changing any algorithms
- Changing method signatures on VisualizerApp

## Steps

### Step 1: Create AudioAnalysisState

Create `src/engine/audio_analysis.rs` with a struct containing all 26 fields
plus `is_milkdrop`. Add a `new()` constructor that initializes them (move
the init code from `app.rs::new()`).

### Step 2: Replace fields in VisualizerApp

In `app.rs`, replace the 26 individual fields with:
```rust
pub(crate) audio_analysis: AudioAnalysisState,
```

Update `new()` to call `AudioAnalysisState::new()`.

### Step 3: Update frame.rs access patterns

Replace all `self.fft_processor` → `self.audio_analysis.fft_processor`, etc.
This is a mechanical search-and-replace across `process_audio_frame()`.

For `is_milkdrop`, it bridges to `render_frame`:
- `self.audio_analysis.is_milkdrop` in process_audio_frame
- `self.audio_analysis.is_milkdrop` passed to render_frame

### Step 4: Verify

- `cargo check` — exit 0
- `cargo test --lib` — all tests pass

## Done criteria

- `AudioAnalysisState` struct exists in new file
- VisualizerApp has ≤15 fields (down from 38)
- `process_audio_frame` accesses state via `self.audio_analysis.X`
- `cargo check` and `cargo test --lib` pass
- plans/README.md row updated
