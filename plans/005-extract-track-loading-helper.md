# Plan 005: Extract track-loading helper to eliminate 5-site duplication

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 8b4f442..HEAD -- src/engine/app.rs src/audio/mod.rs`
> If any in-scope file changed, compare excerpts before proceeding.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: tech-debt
- **Planned at**: commit `8b4f442`, 2026-06-13

## Why this matters

The same 7-line sequence for loading and playing a track is repeated 5 times in `src/engine/app.rs`:
- `new()` directory path (lines 88-96)
- `new()` m3u path (lines 113-121)
- `new()` single file path (lines 124-131)
- `handle_inputs()` NextTrack (lines 524-534)
- `handle_inputs()` PreviousTrack (lines 551-561)
- Auto-advance track (lines 670-679)

A bug fix in one path (e.g., setting `track_meta`) must be replicated to all others, or it silently diverges.

## Current state

Each of the 5+ sites follows this pattern:
```rust
self.state.playlist.current_file = Some(path.clone());
match self.audio.load(&path) {
    Ok(format) => {
        self.state.playlist.track_duration = duration_from_format(&format);
        self.state.playlist.track_format = Some(format);
        self.state.playlist.track_meta = self.audio.get_track_meta();
        self.state.ui.info_scroll = 0;
        self.state.transition(AppState::Playing);
        if let Err(e) = self.audio.play() {
            tracing::error!("Failed to play: {}", e);
        }
    }
    Err(e) => {
        tracing::error!("Failed to load: {}", e);
        self.state.transition(AppState::Paused);
    }
}
```

Note: the `new()` sites don't reset `info_scroll`, while the navigation sites do. The helper should accept a flag or the caller should reset `info_scroll` separately.

## Commands you will need

| Purpose   | Command                        | Expected on success |
|-----------|--------------------------------|---------------------|
| Build     | `cargo build`                  | exit 0              |
| Tests     | `cargo test`                   | 187+ pass           |
| Lint      | `cargo clippy --all-targets`   | exit 0, no warnings |

## Scope

**In scope**:
- `src/engine/app.rs`

**Out of scope**:
- `src/audio/mod.rs` (no changes needed)
- Any changes to the audio loading API

## Steps

### Step 1: Add helper method to VisualizerApp

In `src/engine/app.rs`, add a private helper method:

```rust
/// Load and play a track, updating state and handling errors.
/// Returns Ok(()) on success, Err(()) on load failure (caller should
/// handle the Paused transition).
fn load_and_play_track(
    state: &mut EngineState,
    audio: &mut AudioEngine,
    path: &str,
    reset_scroll: bool,
) -> Result<(), ()> {
    state.playlist.current_file = Some(path.to_string());
    match audio.load(path) {
        Ok(format) => {
            state.playlist.track_duration = duration_from_format(&format);
            state.playlist.track_format = Some(format);
            state.playlist.track_meta = audio.get_track_meta();
            if reset_scroll {
                state.ui.info_scroll = 0;
            }
            state.transition(AppState::Playing);
            if let Err(e) = audio.play() {
                tracing::error!("Failed to play: {}", e);
            }
            Ok(())
        }
        Err(e) => {
            tracing::error!("Failed to load '{}': {}", path, e);
            state.transition(AppState::Paused);
            Err(())
        }
    }
}
```

### Step 2: Replace all 5+ duplication sites

Replace each occurrence of the load-and-play pattern with a call to the helper.

For `new()` directory path (around line 88):
```rust
Self::load_and_play_track(&mut state, &mut audio, &first, false)?;
```

For `new()` m3u path (around line 113):
```rust
Self::load_and_play_track(&mut state, &mut audio, &first, false)?;
```

For `new()` single file (around line 123):
```rust
Self::load_and_play_track(&mut state, &mut audio, &file_path, false)?;
```

For `handle_inputs()` NextTrack (around line 524):
```rust
Self::load_and_play_track(&mut self.state, &mut self.audio, &next_path, true);
```

For `handle_inputs()` PreviousTrack (around line 551):
```rust
Self::load_and_play_track(&mut self.state, &mut self.audio, &track_path, true);
```

For auto-advance (around line 670):
```rust
Self::load_and_play_track(&mut self.state, &mut self.audio, &next_path, true);
```

Note: `load_and_play_track` takes `&mut self.state` and `&mut self.audio` for the navigation cases, but `&mut state` and `&mut audio` for the `new()` cases. Make the method work with both by using generic references, or call it differently in `new()` vs `handle_inputs()`.

**Verify**: `cargo test` → all pass

### Step 3: Verify no behavioral change

```
cargo test && cargo clippy --all-targets
```

## Test plan

- No new tests needed — pure refactoring
- Existing tests validate the affected paths

## Done criteria

- [ ] The 7-line load-and-play sequence appears in exactly one place (the helper method)
- [ ] All 5+ call sites use the helper
- [ ] `cargo test` exits 0
- [ ] `cargo clippy --all-targets` exits 0

## STOP conditions

- The code doesn't match the excerpts
- A step's verification fails twice
- The helper signature can't accommodate all call sites without changing the audio API
