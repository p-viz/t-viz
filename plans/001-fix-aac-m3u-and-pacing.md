# Plan 001: Fix m3u .aac support and audio decode-thread pacing formula

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 8b4f442..HEAD -- src/audio/scan.rs src/audio/player.rs`
> If any in-scope file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `8b4f442`, 2026-06-13

## Why this matters

Two independent bugs affect correctness:
1. `.aac` files in `.m3u` playlists are silently skipped because `parse_m3u` has a narrower `SUPPORTED` list than `scan_audio_files`. Users who build playlists with `.aac` tracks get a subset of their music with no explanation.
2. The audio decode-thread pacing formula divides by `device_rate * 2.0`, but `total_output_frames` counts per-channel frames (not interleaved samples). This makes the thread think only half the real audio duration has elapsed, so it never proactively sleeps and relies entirely on a 2ms backpressure spin-loop. Wastes CPU and causes unnecessary ring-buffer contention.

## Current state

- `src/audio/scan.rs:14` — `scan_audio_files` defines `SUPPORTED: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a", "mp4", "aac"]`
- `src/audio/scan.rs:107` — `parse_m3u` defines `SUPPORTED: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a", "mp4"]` (missing `"aac"`)
- `src/audio/player.rs:549` — `let output_audio_secs = total_output_frames as f64 / (device_rate as f64 * 2.0);`
- `src/audio/player.rs:539` — `total_output_frames += clamped.len() as u64 / 2;` (converts interleaved stereo samples to frames)
- `src/audio/player.rs:516` — `cycle_output_frames += out_frames as u64;` (resampler output is already per-channel frames)

The comment at line 543-545 says "total_output_frames tracks frames AFTER resampling (device_rate)" and "output audio duration = output_frames / (device_rate * channels)". The formula `output_frames / device_rate` gives seconds for per-channel frames. The `* 2.0` is wrong.

## Commands you will need

| Purpose   | Command                        | Expected on success |
|-----------|--------------------------------|---------------------|
| Build     | `cargo build`                  | exit 0              |
| Tests     | `cargo test`                   | 187+ pass           |
| Lint      | `cargo clippy --all-targets`   | exit 0, no warnings |

## Scope

**In scope**:
- `src/audio/scan.rs`
- `src/audio/player.rs`

**Out of scope**:
- Any other audio files
- Any change to the ring buffer or cpal output logic

## Git workflow

- Branch: `advisor/001-fix-aac-pacing`
- Commit per step; message style: `fix(audio): ...`

## Steps

### Step 1: Add `"aac"` to parse_m3u SUPPORTED list

In `src/audio/scan.rs:107`, change:
```rust
const SUPPORTED: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a", "mp4"];
```
to:
```rust
const SUPPORTED: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a", "mp4", "aac"];
```

**Verify**: `cargo test` → all pass, no new warnings

### Step 2: Fix pacing formula in decode thread

In `src/audio/player.rs:549`, change:
```rust
let output_audio_secs = total_output_frames as f64 / (device_rate as f64 * 2.0);
```
to:
```rust
let output_audio_secs = total_output_frames as f64 / device_rate as f64;
```

Also update the comment at lines 543-545 to remove the incorrect reference to `channels`:
```
// Real-time pacing: sleep so the decode thread runs at audio rate.
// total_output_frames tracks per-channel frames at device_rate.
// Sleep based on device_rate so output audio duration = frames / device_rate.
```

**Verify**: `cargo build` → exit 0; `cargo clippy --all-targets` → exit 0

### Step 3: Verify both changes

Run full test suite:
```
cargo test
```
Expected: 187+ tests pass, 0 failures.

## Test plan

- No new tests needed — both fixes are one-line changes to existing constants/formulas
- Existing audio tests cover the affected code paths

## Done criteria

- [ ] `src/audio/scan.rs:107` SUPPORTED list includes `"aac"`
- [ ] `src/audio/player.rs:549` formula is `total_output_frames / device_rate` (no `* 2.0`)
- [ ] `cargo test` exits 0
- [ ] `cargo clippy --all-targets` exits 0
- [ ] No files outside scope modified (`git status`)

## STOP conditions

- The code at the locations in "Current state" doesn't match the excerpts
- A step's verification fails twice after a reasonable fix attempt
- The fix appears to require touching an out-of-scope file
