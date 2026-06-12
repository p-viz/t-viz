# Plan 017: Replace fft_buffer Mutex with lock-free ring buffer

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: MEDIUM
- **Depends on**: none
- **Category**: bug + perf
- **Findings**: #14 (audio drops), #20 (O(n) memmove)

## Why this matters

The `fft_buffer: Arc<Mutex<Vec<f32>>>` is shared between cpal callbacks
(audio thread, ~48kHz) and the main loop (60Hz). Two problems:

1. **Audio drops (bug #14):** The cpal callback uses `if let Ok(mut fb) = lock()`
   — non-blocking. When the main loop holds the lock (copying 32KB + RMS
   computation), the callback silently skips that cycle, dropping audio
   samples. During first-time shader compilation (which can take 100ms+),
   multiple callback cycles are lost.

2. **O(n) memmove (perf #20):** The cpal callback does `extend` + `drain(..n)`
   on a Vec, which is O(n) per callback (~48kHz). The main loop copies the
   entire buffer tail under the lock.

The `ringbuf` crate (already a dependency, v0.4) provides a lock-free SPSC
ring buffer that eliminates both issues.

## Current state

- `src/audio/player.rs:50` — `fft_buffer: Arc<Mutex<Vec<f32>>>`
- `src/audio/player.rs:115` — `fft_buffer_size = FFT_SIZE * 2` (8192)
- cpal callbacks: `player.rs:175, 258, 291` — lock, extend, drain
- main loop: `frame.rs:191` — lock, copy tail, compute RMS
- decode thread: `player.rs:405, 429` — lock, clear (on EOF/error)

## Scope

**In scope**:
- `src/audio/player.rs` — replace `Arc<Mutex<Vec<f32>>>` with ringbuf SPSC
- `src/audio/mod.rs` — update accessor and dummy buffer
- `src/engine/frame.rs` — read from ring buffer instead of Mutex lock

**Out of scope**:
- The `ringbuf` crate is already in Cargo.toml — no dependency change
- Changing FFT_SIZE or buffer capacity
- The cpal output stream setup

## Architecture

Replace with `ringbuf::HeapRb<f32>` (lock-free SPSC):
- Producer: cpal callback thread (single producer)
- Consumer: main loop (single consumer)
- Capacity: 8192 f32s (same as current cap)
- On overflow: overwrite oldest data (ring buffer semantics)
- Main loop reads available samples, computes RMS on the read slice

The decode thread's `clear()` operation becomes: drop the old ring buffer,
create a new one (or use a reset method if available).

## Steps

### Step 1: Replace fft_buffer type in AudioPlayer

Change `fft_buffer: Arc<Mutex<Vec<f32>>>` to use `HeapRb<f32>` with
a producer/consumer split. The ringbuf crate's `HeapRb::new(8192)` creates
the buffer; `.split()` gives `(Producer<f32>, Consumer<f32>)`.

Store the `Consumer` on `AudioPlayer` (accessible from main loop).
The `Producer` is cloned into cpal callbacks.

### Step 2: Update cpal callbacks

Replace the `lock() + extend + drain` pattern with `producer.push_slice(data)`.
The push_slice on a ring buffer overwrites oldest data on overflow — no
allocation, no lock.

### Step 3: Update main loop read

Replace `frame.rs:191`'s `fft_buf.lock()` + copy pattern with:
```rust
let available = consumer.len();
let mut samples = vec![0.0f32; available];
consumer.pop_slice(&mut samples);
```
Then compute de-interleave and RMS on the local `samples` vec.

Actually — to avoid the allocation, use a pre-allocated ring buffer read
directly. The ringbuf `Consumer` has `pop_slice` which copies into a
pre-allocated slice. We can read directly into the existing stack arrays.

### Step 4: Update decode thread clear

Replace `fb.clear()` with re-initializing the ring buffer (drop old,
create new) or draining all elements.

### Step 5: Update AudioEngine accessors

Change `player_fft_buffer()` to return something the main loop can
read from without a Mutex. Options:
- Return the `Consumer` directly (it's Send)
- Or read in the callback and store a snapshot

### Step 6: Verify

- `cargo check` — exit 0
- `cargo test --lib` — all tests pass
- Manual: play audio and confirm visualization still works

## Done criteria

- No `Mutex` on fft_buffer
- cpal callback never blocks
- Main loop reads without lock contention
- `cargo check` and `cargo test --lib` pass
- plans/README.md row updated

## Risk

MEDIUM — this changes the audio data path which is hard to test in
unit tests. The ringbuf SPSC semantics are well-tested in the crate,
but the integration with cpal callbacks needs careful manual testing.
If the refactor proves too risky, fall back to shrinking the lock
hold time (move RMS computation outside the lock).
