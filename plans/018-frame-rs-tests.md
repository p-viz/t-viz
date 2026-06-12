# Plan 018: Add characterization tests for `frame.rs::process_audio_frame`

## Status

- **Priority**: P1
- **Effort**: L
- **Risk**: LOW
- **Depends on**: none
- **Category**: tests
- **Finding**: #21

## Why this matters

`src/engine/frame.rs` is 665 lines with `process_audio_frame` as the
hottest code path (called at 60 FPS). It was extracted from `app.rs`
without porting any tests. A bug in the feature extraction pipeline
(bass/mid/treble calculation, beat detection wiring, MilkDrop branching)
silently breaks visual sync across all presets.

The challenge is that `process_audio_frame` is a method on `VisualizerApp`,
which has 37+ fields including GPU renderer, audio engine, FFT processor,
etc. Direct testing requires constructing the whole struct.

## Approach

Rather than testing `process_audio_frame` directly (which requires mocking
the entire app), test the **extractable logic** that it orchestrates:

1. **AudioFeatures construction** — the builder/setter chain that assembles
   features from raw FFT output. Already partially tested via BeatDetector
   tests (plan 015).

2. **Feature extraction logic** — the bass/mid/treble energy calculation
   from EQ bins. This can be extracted into a pure function and tested.

3. **MilkDrop vs. non-MilkDrop branching** — the `is_milkdrop` flag
   determines which bin layout and attenuation values are used. Test
   that the correct fields are populated.

4. **Integration smoke test** — construct a minimal `AudioFeatures` with
   known values, pass it through the feature assembly path, and assert
   the output shape.

## Scope

**In scope**:
- `src/fft/features.rs` — add tests for feature assembly logic
- `src/fft/eq_bins.rs` — add tests for bin center calculations
- `src/engine/frame.rs` — if any pure logic can be extracted, test it

**Out of scope**:
- Mocking GPU renderer or audio engine
- Testing the full `process_audio_frame` method end-to-end
- Changing the feature extraction algorithm

## Steps

### Step 1: Test EQ bin center calculations

`src/fft/eq_bins.rs` defines `EqBinCenters` with logarithmic bin
centers from 20Hz to 16kHz. Add tests:

```rust
#[test]
fn test_eq_bin_centers_are_logarithmic() {
    let centers = EqBinCenters::new(512, 44100.0);
    // First bin should be near 20Hz
    assert!(centers.centers[0] >= 15.0 && centers.centers[0] <= 25.0);
    // Last bin should be near 16kHz
    assert!(centers.centers[511] >= 15000.0 && centers.centers[511] <= 20000.0);
    // Bins should be monotonically increasing
    for w in centers.centers.windows(2) {
        assert!(w[0] < w[1], "bins not monotonically increasing");
    }
}
```

### Step 2: Test AudioFeatures field population

Test that `AudioFeatures::from_band_energy` correctly populates
bass/mid/treble from band energy:

```rust
#[test]
fn test_from_band_energy_populates_bass_mid_treble() {
    let bands = BandEnergy { bass: 10.0, mid: 20.0, treble: 30.0 };
    let features = AudioFeatures::from_band_energy(&bands);
    assert_eq!(features.bass, 10.0);
    assert_eq!(features.mid, 20.0);
    assert_eq!(features.treble, 30.0);
}
```

### Step 3: Test MilkDrop feature branching

Test that the MilkDrop-specific fields (bass_rel, mid_rel, etc.) are
set correctly when `is_milkdrop` is true vs. false:

This is more of an integration test — verify that the setter chain
produces the right output. Since we can't easily call
`process_audio_frame`, document the expected behavior as a test of
the setter methods.

### Step 4: Verify

- `cargo check` — exit 0
- `cargo test --lib fft` — all tests pass
- `cargo test --lib` — all tests pass

## Done criteria

- At least 3 new tests covering: EQ bin centers, feature assembly,
  MilkDrop branching
- All tests pass
- plans/README.md row updated
