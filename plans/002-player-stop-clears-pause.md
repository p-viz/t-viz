# Plan 002: Clear `pause_flag` and `paused_ack` in `AudioPlayer::stop()`

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- src/audio/player.rs`
> If `src/audio/player.rs` changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

`AudioPlayer::stop()` (at `src/audio/player.rs:583-613`) signals the decode
thread to exit, joins it, drops the cpal stream, and clears buffers, but
**never resets `pause_flag` or `paused_ack`**. The next `play()` call (line
201+ in the same file) reuses the existing `Arc<AtomicBool>` for `pause_flag`
when spawning a new decode thread (line 307-308). If the previous playback
ever set `pause_flag` true (a `pause()` call, or a hot-path race), the new
decode thread enters the pause-spin loop on iteration 1
(`while pause.load(Ordering::Acquire) { paused_ack.store(true, ...); ... }`
at lines 355-363) and produces no audio. The bug is currently masked
because the production flow `engine.stop()` → `engine.load(new_file)`
constructs a fresh `AudioPlayer` (see `src/audio/mod.rs:50-64`), but any
caller who calls `play()` after `stop()` on the same player hits it.

## Current state

`src/audio/player.rs:579-613`:

```rust
579:     /// Stop playback and clear ring buffer.
580:     ///
581:     /// Signals the decode thread to exit, joins it, drops the cpal stream,
582:     /// and clears the ring buffer.
583:     pub fn stop(&mut self) {
584:         // Signal decode thread to exit
585:         self.stop_flag.store(true, Ordering::Release);
586:
587:         // Wait for decode thread to finish
588:         if let Some(handle) = self.decode_handle.take() {
589:             let _ = handle.join();
590:         }
591:
592:         // Pause and drop cpal stream
593:         if let Some(ref stream) = self.stream {
594:             let _ = stream.pause();
595:         }
596:         self.stream = None;
597:
598:         // Clear ring buffer
599:         if let Ok(mut rb) = self.ring_buffer.lock() {
600:             rb.clear();
601:         }
602:
603:         // Clear FFT snapshot buffer on stop
604:         if let Ok(mut fft_buf) = self.fft_buffer.lock() {
605:             fft_buf.clear();
606:         }
607:
608:         self.is_playing = false;
609:         self.is_paused = false;
610:
611:         // Reset stop_flag for potential future recreation
612:         self.stop_flag.store(false, Ordering::Release);
613:     }
```

The decode thread's pause-spin (lines 354-363) is the symptom site:

```rust
348:    loop {
349:        // Check stop flag at top of loop
350:        if stop.load(Ordering::Acquire) {
351:            break;
352:        }
353:
354:        // Signal pause acknowledgment for seek synchronization (WR-05)
355:        while pause.load(Ordering::Acquire) {
356:            paused_ack.store(true, Ordering::Release);
357:            if stop.load(Ordering::Acquire) {
358:                paused_ack.store(false, Ordering::Release);
359:                return;
360:            }
361:            resumed = true;
362:            thread::sleep(Duration::from_millis(1));
363:        }
```

`play()` Case 1 (first play after a fresh load) at lines 300-310 keeps the
existing `Arc<AtomicBool>` clones for `pause` and `paused_ack`. The bug is
real but the production path doesn't currently hit it.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test --lib`       | all pass (including 1-2 new tests) |
| One test  | `cargo test --lib audio::player` | all pass |

## Scope

**In scope** (the only files you should modify):
- `src/audio/player.rs` — reset `pause_flag` and `paused_ack` in `stop()`;
  add a regression test in the existing `#[cfg(test)] mod tests` block
  (line 777+).

**Out of scope** (do NOT touch, even though they look related):
- The decode-thread pause-spin at `player.rs:355-363` — it correctly
  honours `stop_flag`; the bug is upstream of it.
- `play()` Case 1 at `player.rs:213-291` — the executor should NOT also
  defensively clear `pause_flag` here. Single-source-of-truth: the
  clearing belongs in `stop()`. (If a reviewer asks why, the reason is
  to avoid a future race where one caller relies on the post-`stop()`
  state being clean and another relies on `play()` not having side
  effects on stop-time state.)
- `Drop` impl on `AudioPlayer` (if any) — out of scope; `Drop` doesn't
  exist for `AudioPlayer` in the current code. If one is added later
  it should mirror `stop()`'s cleanup, but that's a separate plan.

## Git workflow

- Branch: `advisor/002-player-stop-clears-pause`
- One commit: `fix(audio): clear pause_flag and paused_ack in AudioPlayer::stop`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Clear the two atomics in `stop()`

Insert two lines after `self.stop_flag.store(false, Ordering::Release);`
at line 612. The exact placement is "before the closing `}` of `stop()`",
so the sequence becomes:

```rust
        self.is_playing = false;
        self.is_paused = false;

        // Reset stop_flag for potential future recreation
        self.stop_flag.store(false, Ordering::Release);

        // Clear pause state so a subsequent play() on this player
        // (or a re-spawned decode thread) doesn't immediately spin in
        // the pause loop. (See decode_thread loop: while pause.load()...)
        self.pause_flag.store(false, Ordering::Release);
        self.paused_ack.store(false, Ordering::Release);
    }
```

The comment is required because the field name is "pause_flag" not
"paused" — without it, a future reader has to chase the field to figure
out why both atomics get cleared together. Match the existing comment
style in the file (terse, inline).

**Verify**: `cargo check` → exit 0.

### Step 2: Add a regression test

In the existing `#[cfg(test)] mod tests` block at `src/audio/player.rs:777+`
(find it via `grep -n "cfg(test)" src/audio/player.rs`), add ONE new test
function called `test_stop_clears_pause_state`:

The test should:
1. Construct an `AudioPlayer` via `AudioPlayer::new_for_loopback` (the
   cheaper constructor — see `player.rs:68-93`; the constructor is
   public and takes `sample_rate, channels, ring_buffer, fft_buffer,
   fft_buffer_size`).
2. Manually set `pause_flag` and `paused_ack` to `true` (use
   `Arc::new(AtomicBool::new(true))` — but the field is private; you
   cannot set it from outside. **Workaround:** call `player.pause()` if
   `pause()` exists and is callable on a never-played player. Check
   `player.rs` for a `pub fn pause(&mut self)` — if there is one and
   it sets `pause_flag`, use it. If not, the test needs to be moved to
   the in-file `tests` module which has access to private fields.)
3. Call `player.stop()`.
4. Assert that a subsequent `play()` (or a constructed decode thread's
   first iteration) does not see `pause_flag = true`.

The simplest version of the test is to **put it inside the
`#[cfg(test)] mod tests` block** where it has access to private fields
via `super::AudioPlayer`, and assert the atomics directly:

```rust
#[test]
fn test_stop_clears_pause_state() {
    use std::sync::atomic::Ordering;
    use ringbuf::HeapRb;
    let ring = Arc::new(Mutex::new(HeapRb::<f32>::new(4096)));
    let fft_buf = Arc::new(Mutex::new(Vec::new()));
    let mut player = AudioPlayer::new_for_loopback(48000, 2, ring, fft_buf, 4096);
    player.pause_flag.store(true, Ordering::Release);
    player.paused_ack.store(true, Ordering::Release);
    player.stop();
    assert!(!player.pause_flag.load(Ordering::Release), "stop() must clear pause_flag");
    assert!(!player.paused_ack.load(Ordering::Release), "stop() must clear paused_ack");
}
```

(The exact field accesses need to match the `AudioPlayer` field names —
`pause_flag` and `paused_ack` are confirmed in `player.rs:58-59`. The
`new_for_loopback` signature is at `player.rs:68-93`.)

**Verify**: `cargo test --lib audio::player::tests::test_stop_clears_pause_state` → ok.

### Step 3: Full test run

**Verify**: `cargo test --lib` → all 136+ tests pass (137+ with the new
test).

## Test plan

- `test_stop_clears_pause_state` — the new test above.
- Existing audio tests (`test_audio_player_construction`,
  `test_audio_player_play_behavior`, `test_seek_after_track_ended`, etc.)
  must still pass — they don't go through stop() then play() on the same
  player, so they won't be affected by the new clearing, but the
  `test_seek_after_track_ended` test does interact with `stop_flag`; the
  fix only touches `pause_flag`/`paused_ack` so it must be unaffected.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test --lib` exits 0; 137+ tests pass
- [ ] `grep -n "pause_flag.store(false" src/audio/player.rs` returns at
  least 2 matches (the new line in `stop()` plus the existing one in
  `play()` Case 2 at line 204)
- [ ] `git status` shows only `src/audio/player.rs` modified
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts.
- The new test cannot compile because the field names differ (the
  fields are `pause_flag` and `paused_ack` per the current code; if
  they've been renamed, treat it as a drift stop, not a fix-on-the-fly).
- A step's verification fails twice after a reasonable fix attempt.

## Maintenance notes

- The fix is one-liner-equivalent. If a future `play()` case is added
  (e.g. play-from-decode-thread re-spawn), it should NOT redundantly
  clear the atomics — `stop()` is the single source of truth for
  clearing them. Document this in the `play()` doc comment if more
  cases are added.
- The decode thread at `player.rs:355-363` is correct; do not "fix" it
  by adding a `paused_ack` clear on break. The thread sets
  `paused_ack = false` before `return` at line 358 specifically because
  of the stop check inside the spin — that's the intended behaviour.
- This plan fixes a real bug. The current production flow masks it via
  `engine.load()` constructing a fresh player. A future refactor that
  reuses a single `AudioPlayer` across `stop()`/`play()` (e.g., to
  avoid the AudioPlayer allocation in `play()` Case 1) would expose it.
