# Plan 015: Detach decode thread on stop instead of blocking join

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/audio/player.rs`

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14

## Why this matters

`AudioPlayer::stop()` (`player.rs:581-588`) sets the stop flag and then calls `handle.join()`, blocking the main thread until the decode thread exits. The decode thread may be sleeping (up to 23ms at `player.rs:548`), causing up to 25ms of main thread blocking on track transitions — more than one full frame at 60fps.

## Current state

- `src/audio/player.rs:581-588` — `stop()` blocks on `handle.join()`
- `src/audio/player.rs:583` — `stop_flag.store(true, Ordering::Release)` signals the thread
- `src/engine/app.rs:546,560,663` — `audio.stop()` called on main thread during track transitions

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/audio/player.rs` — change `stop()` to detach instead of join

**Out of scope**:
- The decode thread logic itself
- Track loading logic in `app.rs`

## Steps

### Step 1: Change stop() to not join the decode thread

Replace the blocking join with a detached approach:

```rust
pub fn stop(&mut self) {
    // Signal decode thread to exit
    self.stop_flag.store(true, Ordering::Release);
    
    // Drop the handle — thread detaches and exits on its own
    self.decode_handle.take();
    
    // Pause and drop cpal stream
    if let Some(ref stream) = self.stream {
        let _ = stream.pause();
    }
    self.stream = None;
    
    // Clear ring buffer
    if let Ok(mut rb) = self.ring_buffer.lock() {
        rb.clear();
    }
    // ... rest of cleanup
}
```

The decode thread will notice `stop_flag` and exit within its current iteration (max ~23ms).

**Verify**: `cargo check` → exit 0

### Step 2: Ensure the ring buffer is cleared before new playback starts

The new track's `play()` call will create a new decode thread that pushes to the same ring buffer. The `rb.clear()` in `stop()` ensures no stale samples remain.

Verify that the ring buffer is the same `Arc<Mutex<HeapRb>>` shared between old and new players. If a new `AudioPlayer` is created per track, the old one is dropped (and its thread exits naturally).

**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: switch tracks rapidly — no audio glitches, no crashes

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -n "handle.join" src/audio/player.rs` — no occurrences in `stop()`
- [ ] `plans/README.md` status row updated

## STOP conditions

- The old decode thread continues writing to the ring buffer after `stop()` — audio corruption. The `stop_flag` check in the decode loop should prevent this, but verify.
- The old thread leaks resources — the thread should exit cleanly when `stop_flag` is set.

## Maintenance notes

- If the decode thread is changed to hold resources that must be explicitly released (beyond what `stop_flag` triggers), the detach approach may need revisiting.
- The current decode thread checks `stop_flag` at the top of each iteration and breaks out of the loop.
