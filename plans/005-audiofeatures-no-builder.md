# Plan 005: Replace the `AudioFeatures` builder chain with a single constructor and mutable setters

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- src/fft/features.rs src/engine/frame.rs`
> If either file changed since this plan was written, compare the "Current
> state" excerpts against the live code before proceeding; on a mismatch,
> treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

`AudioFeatures` is a 16 KB struct (8× `[f32; 512]` arrays plus scalars).
Every `with_*` method at `src/fft/features.rs:100-170` takes
`mut self` and returns `Self` — meaning each chained call copies the full
struct. The caller at `src/engine/frame.rs:418-424` chains seven such
methods in a row (plus one more at line 431 in the `is_milkdrop` branch
and another at line 433 in the `!is_milkdrop` branch):

```rust
let mut features = AudioFeatures::from_band_energy(&bands_energy)
    .with_bins(bins)
    .with_linear_bins(left_linear_bins, right_linear_bins)
    .with_milkdrop_bins(left_milkdrop_bins, right_milkdrop_bins)
    .with_waveforms(waveform, left_waveform, right_waveform)
    .with_i_audio_level(rms_l, rms_r)
    .with_i_date(i_date);

if is_milkdrop {
    features.bass_rel = bass_rel;
    features.mid_rel = mid_rel;
    features.treble_rel = treble_rel;
    features.total_energy_rel = total_energy_rel;
    features = features.with_milkdrop_attenuation(bass_att, mid_att, treble_att, total_energy_att);
} else {
    features = features.with_milkdrop_attenuation(features.bass, features.mid, features.treble, features.total_energy);
}
```

That's 7 full-struct copies for the base chain, then 1–2 more for the
attenuation. At 60 FPS that's ~7.5 MB/s of avoidable stack traffic. The
`is_milkdrop` branch's direct field assignment (lines 427-430) shows the
caller already wants mutable semantics — the builder pattern is the
misfit.

## Current state

`src/fft/features.rs:63-171` (the `impl AudioFeatures` block) — eight
`with_*` methods, all `mut self` → `Self`. Excerpt:

```rust
99:    /// Set bins data and return self (builder pattern).
100:   pub fn with_flux(mut self, flux: f32) -> Self {
101:       self.spectral_flux = flux;
102:       self
103:   }
105:   /// Set beat flag and return self (builder pattern).
106:   pub fn with_beat(mut self, beat: bool) -> Self {
107:       self.beat = beat;
108:       self
109:   }
... (six more, all the same shape) ...
```

The call site is `src/engine/frame.rs:418-438` (full block above).

`AudioFeatures` derives `Copy` (line 4) — so any `mut self` → `Self` is
a 16 KB copy, not a move. The trait derivation is correct (the struct
is all `Copy` fields) but compounds the cost.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test --lib`       | all pass (existing 136 + any new) |
| One test  | `cargo test --lib fft::features` | all pass |

## Scope

**In scope** (the only files you should modify):
- `src/fft/features.rs` — replace the eight `with_*` methods with
  `&mut self` setters; preserve the public method names so callers
  don't need to rename (callers can switch from `audio.with_x(v)` to
  `audio.set_x(v)`).
- `src/engine/frame.rs` — switch the chain in `process_audio_frame`
  to use the new setters, eliminating the intermediate copies.

**Out of scope** (do NOT touch, even though they look related):
- `src/fft/features.rs:4` (`#[derive(Clone, Copy, Debug)]`) — leave
  the `Copy` derive in place. The struct is still `Copy`; the
  `set_*` methods now just need `&mut self` to be on a stack-local
  binding that the caller declares `let mut`. If removing the
  builder breaks any downstream consumer that relies on the
  fluent style, treat that as a STOP condition, not a fix-on-the-fly.
- `src/fft/features.rs::Default` impl (lines 32-61) — keep it.
- Other callers of the `with_*` methods — search via
  `grep -n "with_bins\|with_linear_bins\|with_milkdrop_bins\|with_waveforms\|with_i_audio_level\|with_i_date\|with_flux\|with_beat\|with_milkdrop_attenuation" src/`
  before making the edit. The expected hit list is:
  - `src/engine/frame.rs:418-438` (the chain — fix in this plan)
  - `src/fft/features.rs` doctest examples (if any — search and fix)
  - Possibly test files (search and fix to keep tests passing)

  If a caller uses the chain and cannot be moved to setters easily
  (e.g. it's deep in a doctest), keep the `with_*` methods as
  thin wrappers around the setters (`pub fn with_x(mut self, v: T) -> Self { self.set_x(v); self }`).
  The chained style still copies, but the codebase narrows over
  time as the perf-sensitive callers migrate.

## Git workflow

- Branch: `advisor/005-audiofeatures-no-builder`
- One commit: `perf(fft): replace AudioFeatures builder with &mut self setters`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Add setters, keep `with_*` as wrappers

In `src/fft/features.rs`, replace the eight `with_*` methods
(lines 100-170, between the `from_band_energy` constructor and the
end of the `impl AudioFeatures` block) with **eight setters that
take `&mut self`** and return `()`. The `with_*` methods become
thin wrappers that take `mut self` and call the setter (so the
fluent style still works for non-perf-critical callers). The
wrappers are zero-cost in the sense that the caller is now
explicit about ownership:

```rust
/// Set the spectral flux.
pub fn set_flux(&mut self, flux: f32) { self.spectral_flux = flux; }
/// Set the beat flag.
pub fn set_beat(&mut self, beat: bool) { self.beat = beat; }
/// Set the 512 bins.
pub fn set_bins(&mut self, bins: [f32; 512]) { self.bins = bins; }
/// Set the left/right linear bins.
pub fn set_linear_bins(&mut self, left: [f32; 512], right: [f32; 512]) {
    self.linear_bins_l = left;
    self.linear_bins_r = right;
}
/// Set the left/right milkdrop bins.
pub fn set_milkdrop_bins(&mut self, left: [f32; 512], right: [f32; 512]) {
    self.milkdrop_bins_l = left;
    self.milkdrop_bins_r = right;
}
/// Set the MilkDrop temporal attenuation.
pub fn set_milkdrop_attenuation(&mut self, bass_att: f32, mid_att: f32, treble_att: f32, total_energy_att: f32) {
    self.bass_att = bass_att;
    self.mid_att = mid_att;
    self.treble_att = treble_att;
    self.total_energy_att = total_energy_att;
}
/// Set the mono and stereo waveforms.
pub fn set_waveforms(&mut self, mono: [f32; 512], left: [f32; 512], right: [f32; 512]) {
    self.waveform = mono;
    self.waveform_l = left;
    self.waveform_r = right;
}
/// Set the iAudioLevel (left/right RMS).
pub fn set_i_audio_level(&mut self, l: f32, r: f32) { self.i_audio_level = [l, r]; }
/// Set the iDate (year, month, day, seconds-since-midnight).
pub fn set_i_date(&mut self, date: [f32; 4]) { self.i_date = date; }

// Optional: keep the `with_*` wrappers so other callers don't break.
impl AudioFeatures {
    pub fn with_flux(mut self, flux: f32) -> Self { self.set_flux(flux); self }
    pub fn with_beat(mut self, beat: bool) -> Self { self.set_beat(beat); self }
    pub fn with_bins(mut self, bins: [f32; 512]) -> Self { self.set_bins(bins); self }
    pub fn with_linear_bins(mut self, left: [f32; 512], right: [f32; 512]) -> Self { self.set_linear_bins(left, right); self }
    pub fn with_milkdrop_bins(mut self, left: [f32; 512], right: [f32; 512]) -> Self { self.set_milkdrop_attenuation ... ; self }
    ...
}
```

(You may collapse the two `impl AudioFeatures` blocks into one, or
keep them split — match the existing style; the file already has
one `impl AudioFeatures` and one `impl Default`. Keeping a single
`impl` is fine.)

The doc comments on the setters should be the existing comments
from the `with_*` methods, updated to note the `&mut self` semantics
("Set X. Replaces the previous value."). The `/// Set X data
and return self (builder pattern).` comments on the wrappers should
be kept as-is for any consumers that still use the fluent style.

**Verify**: `cargo check` → exit 0.

### Step 2: Migrate the perf-sensitive call site

Replace `src/engine/frame.rs:418-438` (the `let mut features = ...`
chain and the `is_milkdrop`/`!is_milkdrop` block) with code that uses
the new setters on a `let mut features = ...` binding:

```rust
let mut features = AudioFeatures::from_band_energy(&bands_energy);
features.set_bins(bins);
features.set_linear_bins(left_linear_bins, right_linear_bins);
features.set_milkdrop_bins(left_milkdrop_bins, right_milkdrop_bins);
features.set_waveforms(waveform, left_waveform, right_waveform);
features.set_i_audio_level(rms_l, rms_r);
features.set_i_date(i_date);

if is_milkdrop {
    features.bass_rel = bass_rel;
    features.mid_rel = mid_rel;
    features.treble_rel = treble_rel;
    features.total_energy_rel = total_energy_rel;
    features.set_milkdrop_attenuation(bass_att, mid_att, treble_att, total_energy_att);
} else {
    features.set_milkdrop_attenuation(features.bass, features.mid, features.treble, features.total_energy);
}

let is_beat = self.beat_detector.detect(&features);
features.set_beat(is_beat);
```

This removes all 7 intermediate copies plus the 1–2 attenuation copies
(9-10 avoided per frame). The four direct field assignments for
`bass_rel`/`mid_rel`/`treble_rel`/`total_energy_rel` (currently at
lines 427-430) stay — the executor can collapse them into a
`set_milkdrop_relative(bass_rel, mid_rel, treble_rel, total_energy_rel)`
if desired, but doing so is a small follow-up; the priority here is
removing the builder copies.

**Verify**: `cargo check` → exit 0; no new warnings.

### Step 3: Confirm other callers still compile

`grep -n "with_bins\|with_linear_bins\|with_milkdrop_bins\|with_waveforms\|with_i_audio_level\|with_i_date\|with_flux\|with_beat\|with_milkdrop_attenuation" src/` → review each hit. The wrappers
added in Step 1 keep these compiling. If any test file or doctest uses
the fluent style, no edit is required.

**Verify**: `cargo test --lib` → all tests pass (existing 136 + the
new/preserved).

### Step 4: Optional micro-benchmark (skip if you prefer)

`src/engine/frame.rs:418` is the only hot-path caller. After the
migration, a `cargo test --release` of the existing tests should run
in roughly the same time as before — the savings are real but small
relative to the FFT and GPU readback. Don't add a benchmark under
this plan; flag it for plan 005's reviewer notes if useful.

## Test plan

No new tests required. The existing `fft::features` tests (none
exist currently — see plan for tests) cover the field semantics.
This is a refactor; the public method names and field names are
preserved.

(Plan 022 in the master plan index will add the missing
`BeatDetector` and `AudioFeatures` builder tests; that plan should
be re-run after this one to confirm the new setters are tested.)

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test --lib` exits 0; all 136 tests pass
- [ ] `grep -n "with_flux\|with_beat\|with_bins\|with_linear_bins\|with_milkdrop_bins\|with_milkdrop_attenuation\|with_waveforms\|with_i_audio_level\|with_i_date" src/fft/features.rs` returns 9 lines (8 wrappers + 1 spot-check inside the `impl`)
- [ ] `src/engine/frame.rs:418-438` no longer contains any `.with_x(...)` call (it should be setters)
- [ ] `git status` shows only `src/fft/features.rs` and `src/engine/frame.rs` modified
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts.
- A test in the file uses a `.with_*` chain that cannot be migrated
  to setters easily (a doctest, perhaps). Fall back to keeping the
  wrappers as Step 1 specifies.
- A different `AudioFeatures` consumer exists outside the in-scope
  list (e.g. a downstream tool that uses the fluent style). Note it
  in the executor report; do not change the consumer.

## Maintenance notes

- The wrappers are intentionally kept in this plan for backward
  compatibility. A future cleanup plan can remove the wrappers
  entirely once all in-repo callers use the setters.
- `AudioFeatures` remains `#[derive(Copy)]`. The `set_*` methods
  take `&mut self` to mutate the local; the struct is still freely
  copyable. There is no need to drop `Copy`.
- The setters accept arrays by value (`[f32; 512]`) — this is the
  same as the existing `with_*` signatures, so the caller-side
  cost is identical (passing an array by value copies it; the
  alternative would be `&[f32; 512]` but the perf delta is in
  the noise for 2 KB arrays).
- This plan improves the perf of `process_audio_frame` (called 60/s).
  The real win is in the readability: the call site now reads as a
  sequence of field assignments instead of a chain of temporary
  copies, which matches how Rust code is usually written.
