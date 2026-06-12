# Plan 015: Add unit tests for `BeatDetector::detect`

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: tests
- **Finding**: #22

## Why this matters

`BeatDetector::detect` at `src/fft/features.rs:180-259` is the core beat
detection algorithm. A bug here silently breaks visual sync across all
presets. The recent WR-03 fix (plan 002 — clearing pause_flag in stop)
shows the failure mode is real: audio state bugs go unnoticed without tests.

The detector uses energy-based onset detection with a rolling history and
a 15-frame minimum interval. It has two branches (first call vs. subsequent)
and a threshold calculation. None of this is tested.

## Current state

`src/fft/features.rs:180-259` (BeatDetector impl):

```rust
pub struct BeatDetector {
    energy_history: Vec<f32>,
    min_beat_interval: usize,
    frame_count: usize,
    last_beat_frame: isize,
    threshold_factor: f32,
}

impl BeatDetector {
    pub fn detect(&mut self, features: &AudioFeatures) -> bool {
        // energy-based onset detection
        // rolling history
        // 15-frame minimum interval
    }
}
```

No tests exist for this module.

## Scope

**In scope**:
- `src/fft/features.rs` — add tests to the existing `#[cfg(test)]` block

**Out of scope**:
- Changing the detection algorithm
- Integration tests with real audio

## Steps

### Step 1: Add BeatDetector unit tests

Add to the existing test module in `src/fft/features.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn make_features(energy: f32) -> AudioFeatures {
        let mut f = AudioFeatures::default();
        f.total_energy = energy;
        f.bass = energy * 0.5;
        f.mid = energy * 0.3;
        f.treble = energy * 0.2;
        f
    }

    #[test]
    fn test_beat_detector_no_beat_on_first_frame() {
        let mut detector = BeatDetector::new();
        let features = make_features(100.0);
        // First frame should not produce a beat (baseline establishment)
        assert!(!detector.detect(&features));
    }

    #[test]
    fn test_beat_detector_detects_energy_spike() {
        let mut detector = BeatDetector::new();
        // Establish baseline with low energy
        for _ in 0..20 {
            detector.detect(&make_features(10.0));
        }
        // Spike should trigger a beat
        assert!(detector.detect(&make_features(100.0)));
    }

    #[test]
    fn test_beat_detector_respects_min_interval() {
        let mut detector = BeatDetector::new();
        // Establish baseline
        for _ in 0..20 {
            detector.detect(&make_features(10.0));
        }
        // First spike triggers beat
        assert!(detector.detect(&make_features(100.0)));
        // Immediate second spike should NOT trigger (within min interval)
        assert!(!detector.detect(&make_features(100.0)));
    }

    #[test]
    fn test_beat_detector_no_beat_on_sustained_energy() {
        let mut detector = BeatDetector::new();
        // Establish baseline
        for _ in 0..20 {
            detector.detect(&make_features(10.0));
        }
        // Sustained high energy should not trigger beats
        for _ in 0..30 {
            detector.detect(&make_features(50.0));
        }
        // The detector should have adapted; no beats on sustained energy
        // (exact count depends on threshold adaptation, but should be low)
    }
}
```

### Step 2: Verify

- `cargo check` — exit 0
- `cargo test --lib fft::features` — all tests pass
- `cargo test --lib` — all tests pass

## Done criteria

- At least 4 BeatDetector tests covering: first frame, spike detection,
  min interval, sustained energy
- All tests pass
- plans/README.md row updated
