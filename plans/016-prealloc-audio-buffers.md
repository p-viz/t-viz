# Plan 016: Pre-allocate audio decode buffers

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/audio/player.rs`

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14

## Why this matters

Every decoded audio packet triggers 2-4 heap allocations (`player.rs:469,483,488,494,523`): mono upmix Vec, accumulated drain Vec, output buffer Vec, clamped output Vec. At 44.1kHz stereo this is ~170 allocator calls/sec in the decode thread. Each allocation adds variable latency to the decode→ring buffer pipeline.

## Current state

- `src/audio/player.rs:469` — `samples.iter().flat_map(|&s| [s, s]).collect::<Vec<_>>()` — mono upmix
- `src/audio/player.rs:483` — `accumulated.drain(..(needed * ch)).collect()` — resampler chunk
- `src/audio/player.rs:488` — `vec![0.0f32; max_output * ch]` — output buffer
- `src/audio/player.rs:494` — `out_buf[..(out_frames * ch)].iter().map(...).collect()` — clamped output
- `src/audio/player.rs:523` — `samples.iter().map(|s| s.clamp(-1.0, 1.0)).collect()` — same-rate clamped

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/audio/player.rs` — pre-allocate and reuse buffers in the decode loop

**Out of scope**:
- The resampler logic
- The ring buffer implementation

## Steps

### Step 1: Pre-allocate buffers before the decode loop

Before the decode loop (inside `play()` where the thread closure is defined), add:

```rust
let mut accumulated: Vec<f32> = Vec::with_capacity(4096 * 2);
let mut out_buf: Vec<f32> = Vec::with_capacity(4096 * 2);
let mut clamped: Vec<f32> = Vec::with_capacity(4096 * 2);
let mut stereo_buf: Vec<f32> = Vec::with_capacity(4096 * 2);
```

**Verify**: `cargo check` → exit 0

### Step 2: Replace heap allocations with buffer reuse

For the mono upmix (`player.rs:469`):
```rust
stereo_buf.clear();
stereo_buf.extend(samples.iter().flat_map(|&s| [s, s]));
let samples = &stereo_buf;
```

For the resampler chunk (`player.rs:483`):
```rust
let chunk_len = needed * ch;
out_buf.clear();
out_buf.extend_from_slice(&accumulated[..chunk_len]);
accumulated.drain(..chunk_len);
```

For the output buffer (`player.rs:488`):
```rust
out_buf.resize(max_output * ch, 0.0);
```

For the clamped output (`player.rs:494`):
```rust
clamped.clear();
clamped.extend(out_buf[..(out_frames * ch)].iter().map(|s| s.clamp(-1.0, 1.0)));
```

For the same-rate path (`player.rs:523`):
```rust
clamped.clear();
clamped.extend(samples.iter().map(|s| s.clamp(-1.0, 1.0)));
```

**Verify**: `cargo check` → exit 0

### Step 3: Verify correctness

The clamped buffer is pushed to the ring buffer. Ensure the buffer contents are identical before and after the refactor.

**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: play audio — sound quality should be identical (no clicks/pops from buffer reuse bugs)

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -c "\.collect::<Vec" src/audio/player.rs` — reduced by 3-4
- [ ] `grep -c "vec!\[" src/audio/player.rs` — reduced by 1
- [ ] `plans/README.md` status row updated

## STOP conditions

- Audio corruption — buffers are being reused while still referenced. The decode thread owns all buffers exclusively, so this shouldn't happen.
- The `accumulated` drain logic is wrong — the chunk boundaries differ.

## Maintenance notes

- If the resampler's `input_frames_next()` can return values larger than 4096, the buffer capacities should be adjusted.
- The `stereo_buf` is only needed for mono files; for stereo, the original `samples` are used directly.
