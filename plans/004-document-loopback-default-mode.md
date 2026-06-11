# Plan 004: Document loopback capture as the default audio mode

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 0b881e8..HEAD -- README.md src/engine/app.rs`
> If either file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: 001 (README changes touch the same file; apply plan 001 first to avoid conflicts)
- **Category**: docs
- **Planned at**: commit `0b881e8`, 2026-06-11

## Why this matters

When a user runs `t-viz` without any `--media` argument, the application activates loopback capture — it listens to whatever audio the system is playing (Spotify, YouTube, games, etc.) and visualizes it. This is the default, intentional behavior, but it's undocumented. Users who run `cargo run --release` (no args) see visuals and may not understand where the audio is coming from. Documenting this as the default mode makes the feature discoverable and sets correct expectations. No CLI flag is needed — the code already handles the no-`--media` case correctly.

## Current state

The `README.md` currently shows only file-based invocation in its Usage section (`README.md:31-36`):

    ```
    cargo run --release -- <audio-file>
    cargo run --release -- <audio-file> --preset my-shader.glsl
    cargo run --release -- <audio-file> --preset ./shaders
    cargo run --release -- <audio-file> --preset my-preset.milk
    ```

The Features list (`README.md:7-13`) does not mention loopback or system audio capture.

The actual behavior in `src/engine/app.rs:151-164`:

```rust
} else {
    // Default: loopback capture
    if let Err(e) = engine.start_loopback() {
        tracing::error!("Failed to start loopback: {}", e);
        state.transition(AppState::Playing);
        state.is_loopback = false;
        state.is_demo = true;
        state.demo_message_frames_remaining = 180;
        tracing::info!("No audio device available — running in demo mode");
    } else {
        state.transition(AppState::Playing);
        state.is_loopback = true;
        tracing::info!("Loopback capture started");
    }
}
```

The info bar code at `src/transport/info_bar.rs:182` shows a "Loopback capture active" message during loopback mode (user-visible but undocumented in README).

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |

## Scope

**In scope**:
- `README.md` — add loopback documentation.

**Out of scope**:
- `src/config/cli.rs` — no new `--loopback` flag.
- Any source code files.
- `docs/` files — the loopback behavior is a README-level concern, not a preset/development detail.

## Steps

### Step 1: Add a "Loopback Capture" bullet to the Features list

In `README.md`, add one new bullet to the Features list (after line 7, before "Real-Time FFT"):

```
- **Loopback Capture** — When no audio file is specified, captures and visualizes system-wide audio output (Spotify, YouTube, games, etc.)
```

**Verify**: `cargo check` exits 0 (ensures no source code was accidentally modified).

### Step 2: Add loopback example to the Usage section

Update the first usage example at `README.md:31` from `cargo run --release -- <audio-file>` to show the default loopback mode first. The block should become:

    ```
    cargo run --release              # Loopback capture (system audio)
    cargo run --release --media ~/music/track.mp3
    cargo run --release --media ~/music/track.mp3 --preset my-shader.glsl
    cargo run --release --media ~/music/track.mp3 --preset ./shaders
    ```

The first line with the `#` comment explains the default mode. See the previously applied plan 001 — if that plan already updated the usage section, merge this change into it (the first example with no args should be the loopback example).

**Verify**: `cargo check` exits 0.

### Step 3: Verify the end result

Read the full `README.md` and confirm:
- The Features list includes the loopback bullet.
- The Usage section shows a no-args example with a comment about loopback.

## Test plan

No new tests needed — documentation-only change. `cargo check` ensures no source files were modified.

## Done criteria

Machine-checkable. ALL must hold:

- [ ] `cargo check` exits 0
- [ ] `grep -n "Loopback" README.md` returns at least 2 matches (one in Features, one in Usage)
- [ ] `grep -n "system" README.md` returns at least 1 match (the loopback description)
- [ ] No files outside `README.md` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The README has been substantially restructured since this plan was written.
- Any file outside `README.md` is modified.
- The loopback behavior described in the code has changed (check `src/engine/app.rs:151-164` — if it no longer represents the default no-`--media` path, the docs would be wrong).

## Maintenance notes

- If a `--loopback` flag is ever added in the future, this README section will need updating to distinguish explicit `--loopback` from the default behavior.
- If demo mode gets more prominent features, it may warrant its own documentation alongside loopback.