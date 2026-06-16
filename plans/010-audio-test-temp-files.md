# Plan 010: Improve audio test temp file isolation and cleanup

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/audio/loader.rs src/audio/player.rs`
> If either file changed, verify the temp-file patterns match the excerpts below;
> on a mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: tests
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

Tests in `src/audio/loader.rs` and `src/audio/player.rs` write real WAV files to temp directories for testing. Two issues:

1. **Weak isolation**: `loader.rs` tests share a PID-based temp dir (`t_viz_test_{PID}`). If a prior test leaked files, the next test may start with stale data in the directory.
2. **Silent cleanup failure**: Cleanup uses `let _ = std::fs::remove_file(...)` — a panic between file creation and cleanup leaves temp files behind. The `let _ =` pattern also suppresses legitimate errors that should be surfaced.

## Current state

`src/audio/loader.rs`, lines 304–326:
```rust
#[test]
fn test_loader_synthetic_wav_44100_mono() {
    let dir = std::env::temp_dir().join(format!("t_viz_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("test_44100_mono.wav");
    write_test_wav(&path, 44100, 1).expect("failed to write test WAV");
    // ... assertions ...
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_dir(&dir);
}
```

Same pattern at lines 338–350 and 352–370 in loader.rs.

`src/audio/player.rs`, lines 1291–1299:
```rust
fn create_loaded_audio() -> LoadedAudio {
    static TEST_COUNTER: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "t_viz_test_player_{}",
        TEST_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::create_dir_all(&dir);
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Tests     | `cargo test -- audio`    | all pass            |

## Scope

**In scope**:
- `src/audio/loader.rs` — the `#[cfg(test)]` module's temp directory handling
- `src/audio/player.rs` — the `#[cfg(test)]` module's `create_loaded_audio()` function

**Out of scope**:
- Adding a new crate dependency (e.g., `tempfile`) — doing so would change `Cargo.toml` and the lockfile. Use `std::fs` only.
- Changing the WAV file generation logic

## Git workflow

- Branch: `advisor/010-audio-test-temp-files`
- Commit message style: `test: improve audio test temp file isolation with unique dirs per test`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Fix loader.rs temp directory isolation

In `src/audio/loader.rs`, replace the shared PID-based temp dir with unique dirs per test:

Change from:
```rust
let dir = std::env::temp_dir().join(format!("t_viz_test_{}", std::process::id()));
let _ = std::fs::create_dir_all(&dir);
```

To unique dirs e.g. using a static counter like player.rs does, or using a UUID-like approach. For simplicity, use a static atomic counter similar to `player.rs`:

```rust
use std::sync::atomic::{AtomicU32, Ordering};
static LOADER_TEST_COUNTER: AtomicU32 = AtomicU32::new(0);
let test_id = LOADER_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
let dir = std::env::temp_dir().join(format!("t_viz_test_loader_{}", test_id));
let _ = std::fs::create_dir_all(&dir);
```

**Verify**: Each test function in the module uses a unique counter per dir, not a shared PID.

### Step 2: Improve cleanup with `expect`

Replace `let _ =` cleanup with `.expect()` to surface cleanup failures:

Change from:
```rust
let _ = std::fs::remove_file(&path);
let _ = std::fs::remove_dir(&dir);
```

To:
```rust
let _ = std::fs::remove_file(&path)
    .unwrap_or_else(|e| eprintln!("WARN: failed to remove temp file {:?}: {}", path, e));
let _ = std::fs::remove_dir(&dir)
    .unwrap_or_else(|e| eprintln!("WARN: failed to remove temp dir {:?}: {}", dir, e));
```

Apply this pattern to all three test functions in `loader.rs` and the `create_loaded_audio()` cleanup in `player.rs`.

**Verify**: `grep -n "remove_file\|remove_dir" src/audio/loader.rs src/audio/player.rs` shows `unwrap_or_else` or `expect` instead of bare `let _ =`.

### Step 3: Run audio tests

```
cargo test -- audio
```
→ All tests pass.

## Test plan

Run the audio tests to verify:
```
cargo test -- audio
```
→ All pass. If a test panics during execution, the cleanup should at least report the failure rather than suppress it.

## Done criteria

- [ ] No two loader.rs test functions share the same temp directory path
- [ ] All `let _ = std::fs::remove_file(...)` and `let _ = std::fs::remove_dir(...)` calls use `.unwrap_or_else(|e| eprintln!("WARN: ..."))` to surface failures
- [ ] `cargo test -- audio` exits 0
- [ ] No files outside `src/audio/loader.rs` and `src/audio/player.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The temp directory patterns in `loader.rs` and `player.rs` don't match the excerpts above
- Adding the static counter creates a compilation error (e.g., missing import of `AtomicU32`)
- `cargo test -- audio` fails

## Maintenance notes

If `tempfile` crate is added as a dependency in the future (recommended), these test helpers should be replaced with `tempfile::TempDir` which auto-cleans on drop — that's the idiomatic Rust pattern. No reviewer scrutiny needed for these changes.