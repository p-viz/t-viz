# Plan 006: Migrate symphonia from 0.5 to 0.6

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 3807558..HEAD -- Cargo.toml src/audio/loader.rs src/audio/player.rs src/audio/mod.rs`
> If any of these files changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: MED
- **Depends on**: none
- **Category**: dependencies
- **Planned at**: commit `3807558`, 2026-06-11

## Why this matters

`symphonia` is pinned at version `0.5` in `Cargo.toml` (resolved to `0.5.5` in `Cargo.lock`). Version `0.6` has been released with several API improvements: a new probe API, per-codec feature flag crates, and changes to the decode loop return types. Staying on `0.5` means missing bug fixes, new codec support, and ecosystem compatibility improvements. The migration is moderate effort because the probe and decode APIs changed, but the crate is well-maintained with a migration guide.

## Current state

`Cargo.toml:7`:

```toml
symphonia = { version = "0.5", features = ["mp3", "flac", "ogg", "wav", "isomp4", "aac"] }
```

The codebase uses symphonia in three files:

**`src/audio/loader.rs`** — imports and probe setup (lines 4-9, 80-160):

```rust
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::probe::Hint;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::meta::{MetadataOptions, StandardTagKey};
```

The probe call at line 95-96:

```rust
let mut probe_result = symphonia::default::get_probe()
    .format(&hint, mss, &fmt_opts, &meta_opts)
    .map_err(|e| match e {
        SymphoniaError::Unsupported(_) => AudioError::UnsupportedFormat(e.to_string()),
        SymphoniaError::IoError(_) => AudioError::Format(e.to_string()),
        _ => AudioError::Format(e.to_string()),
    })?;
```

Track selection at line 153-154:

```rust
let track = format_reader
    .default_track()
    .ok_or_else(|| AudioError::Format("no default audio track found".to_string()))?;
```

Decoder creation at lines 188-195:

```rust
let dec_opts = DecoderOptions {
    verify: Some(false),
};
let decoder = symphonia::default::get_codecs()
    .make(&track.codec_params, &dec_opts)
    .map_err(|e| AudioError::Format(e.to_string()))?;
```

**`src/audio/player.rs`** — decode loop at lines 385-431:

```rust
match audio.format_reader.next_packet() {
    Ok(packet) => { /* decode */ }
    Err(SymphoniaError::ResetRequired) => { /* handle */ }
    Err(SymphoniaError::IoError(_)) => break,
    Err(e) => {
        error!("Decode error: {}", e);
        break;
    }
}
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all 125 pass        |

## Scope

**In scope**:
- `Cargo.toml` — update symphonia version
- `src/audio/loader.rs` — update probe API, `default_track()`, and `DecoderOptions` API
- `src/audio/player.rs` — update `next_packet()` return type handling

**Out of scope**:
- `src/audio/mod.rs` — only re-exports and delegates; no symphonia API used directly (verify after changes).
- `src/audio/seek.rs` — no symphonia imports.
- Any other files.

## Steps

### Step 1: Update the symphonia version in Cargo.toml

Change `Cargo.toml:7` from:

```toml
symphonia = { version = "0.5", features = ["mp3", "flac", "ogg", "wav", "isomp4", "aac"] }
```

to:

```toml
symphonia = { version = "0.6", features = ["mp3", "flac", "ogg", "wav", "isomp4", "aac"] }
```

Run `cargo update -p symphonia` to update the lockfile.

**Verify**: `cargo check` — this will likely fail due to API changes. That's expected at this point.

### Step 2: Update the probe API in loader.rs

In `src/audio/loader.rs`, change the probe call from `symphonia::default::get_probe().format(...)` to `symphonia::default::get_probe().probe(...)`.

The symphonia 0.6 `probe()` method returns a `FormatReader` directly instead of a `ProbeResult`. The metadata extraction changes accordingly.

**Replace:**
```rust
let mut probe_result = symphonia::default::get_probe()
    .format(&hint, mss, &fmt_opts, &meta_opts)
    .map_err(|e| match e {
        SymphoniaError::Unsupported(_) => AudioError::UnsupportedFormat(e.to_string()),
        SymphoniaError::IoError(_) => AudioError::Format(e.to_string()),
        _ => AudioError::Format(e.to_string()),
    })?;
```

**With:**
```rust
use symphonia::core::formats::probe::Probe;
let mut format_reader = symphonia::default::get_probe()
    .probe(&hint, mss, fmt_opts, meta_opts)
    .map_err(|e| match e {
        SymphoniaError::Unsupported(_) => AudioError::UnsupportedFormat(e.to_string()),
        SymphoniaError::IoError(_) => AudioError::Format(e.to_string()),
        _ => AudioError::Format(e.to_string()),
    })?;
```

NOTE: In symphonia 0.6, `probe()` takes `fmt_opts` and `meta_opts` by value (not by reference). Remove the `&` on these arguments.

Also update the metadata extraction. In 0.6, probe-level metadata is accessed differently. The `FormatReader` returned by `probe()` has a `metadata()` method. Remove the old probe-level metadata block (lines 105-127 that access `probe_result.metadata.get()`) — in 0.6, metadata is fully available through `format_reader.metadata().current()`.

The format-level metadata block (lines 131-148 that access `probe_result.format.metadata().current()`) should now use `format_reader.metadata().current()` directly. Remove the `let format_reader = probe_result.format;` line at line 150 since `format_reader` is now returned directly from `probe()`.

**Verify**: `cargo check` exits 0.

### Step 3: Update `default_track()` to use `TrackType`

In symphonia 0.5, `format_reader.default_track()` returns the default audio track without needing a parameter. In 0.6, it requires `TrackType::Audio`.

Replace line 153-154 in `loader.rs`:

```rust
let track = format_reader
    .default_track()
    .ok_or_else(|| AudioError::Format("no default audio track found".to_string()))?;
```

With:

```rust
use symphonia::core::formats::TrackType;
let track = format_reader
    .default_track(TrackType::Audio)
    .ok_or_else(|| AudioError::Format("no default audio track found".to_string()))?;
```

**Verify**: `cargo check` exits 0.

### Step 4: Update `DecoderOptions` to `AudioDecoderOptions`

In symphonia 0.6, `DecoderOptions` was renamed to `AudioDecoderOptions`.

Replace the import:

```rust
use symphonia::core::codecs::DecoderOptions;
```

With:

```rust
use symphonia::core::codecs::audio::AudioDecoderOptions;
```

And replace the decoder creation (around lines 188-195):

```rust
let dec_opts = DecoderOptions {
    verify: Some(false),
};
let decoder = symphonia::default::get_codecs()
    .make(&track.codec_params, &dec_opts)
    .map_err(|e| AudioError::Format(e.to_string()))?;
```

With:

```rust
let dec_opts: AudioDecoderOptions = Default::default();
// If your 0.5 code had `verify: Some(false)`, use `AudioDecoderOptions { verify: false }` — check the 0.6 API.
// In many cases, `Default::default()` is sufficient.
let decoder = symphonia::default::get_codecs()
    .make_audio_decoder(
        track.codec_params.as_ref()
            .ok_or_else(|| AudioError::Format("missing codec params".to_string()))?
            .audio()
            .ok_or_else(|| AudioError::Format("track is not audio".to_string()))?,
        &dec_opts,
    )
    .map_err(|e| AudioError::Format(e.to_string()))?;
```

NOTE: In 0.6, `get_codecs().make()` was replaced by `get_codecs().make_audio_decoder()` which takes the audio-specific codec parameters and `AudioDecoderOptions`. The `track.codec_params` is an `Option<&CodecParameters>` — use `.as_ref()` and then `.audio()` to get the audio-specific parameters.

**Verify**: `cargo check` exits 0.

### Step 5: Update `next_packet()` return type handling

In symphonia 0.6, `next_packet()` returns `Result<Option<Packet>, Error>` instead of `Result<Packet, Error>`. The `Ok(None)` case indicates end of stream.

In `src/audio/player.rs` around line 385, update the decode loop:

Replace:

```rust
match audio.format_reader.next_packet() {
    Ok(packet) => { /* decode */ }
    Err(SymphoniaError::ResetRequired) => { /* handle */ }
    Err(SymphoniaError::IoError(_)) => break,
    Err(e) => {
        error!("Decode error: {}", e);
        break;
    }
}
```

With:

```rust
match audio.format_reader.next_packet() {
    Ok(Some(packet)) => { /* decode */ }
    Ok(None) => {
        // End of stream
        audio.track_ended.store(true, Ordering::SeqCst);
        break;
    }
    Err(SymphoniaError::ResetRequired) => { /* handle */ }
    Err(SymphoniaError::IoError(_)) => break,
    Err(e) => {
        error!("Decode error: {}", e);
        break;
    }
}
```

**Verify**: `cargo check` exits 0.

### Step 6: Run the test suite

**Verify**: `cargo test` exits 0 with 125 tests passed.

## Test plan

The existing test suite covers audio loading (synthetic WAV generation + symphonia decoding) and audio player construction. All 125 tests should pass after the migration. Pay particular attention to:

- `audio::loader::tests::test_loader_synthetic_wav_44100_mono`
- `audio::loader::tests::test_loader_synthetic_wav_different_rate`
- `audio::player::tests::test_audio_player_construction`
- `audio::player::tests::test_audio_player_play_behavior`
- `audio::player::tests::test_seek_after_track_ended`

## Done criteria

Machine-checkable. ALL must hold:

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0 with 125 tests passed
- [ ] `grep -n 'symphonia.*version.*"0\.5"' Cargo.toml` returns zero matches (0.5 is gone)
- [ ] `grep -n 'symphonia.*version.*"0\.6"' Cargo.toml` returns at least one match
- [ ] No files outside the in-scope list are modified (`git status`; `Cargo.lock` changes are expected)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- `symphonia` 0.6 is not published on crates.io (check before starting).
- `cargo test` reports fewer passing tests than before the migration.
- Any API change requires modifying files outside the in-scope list.
- The `AudioDecoderOptions` struct fields differ significantly from what's described above — consult the symphonia 0.6 migration guide at https://github.com/pdeljanov/symphonia/blob/main/docs/guides/migration/0p6.md.

## Maintenance notes

- If a future symphonia version (0.7+) is adopted, the same three files will need updating. The probe and decode patterns are now close to the symphonia 0.6 getting-started examples.
- The `isomp4` and `aac` features are retained for M4A/AAC support. Verify they still exist as feature flags in 0.6 (they were split into separate crates in 0.6). If they don't, the correct incantation is `symphonia-format-isomp4` and `symphonia-codec-aac` as separate dependencies.