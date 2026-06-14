# Plan 018: Use pop_slice in cpal callback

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

The cpal output callback (`player.rs:252-255`) reads samples one-at-a-time via `try_pop()` in a loop. Each `try_pop()` has function call overhead plus atomic operations. Using `pop_slice()` would fill the entire buffer in one operation, reducing per-element overhead and shortening the Mutex hold time in the real-time callback.

## Current state

- `src/audio/player.rs:252-255` — element-by-element `try_pop()` loop in cpal callback
- `src/audio/player.rs:642` — `pop_slice()` is already used for the FFT consumer path (proves the API is available)

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/audio/player.rs` — change cpal callback to use `pop_slice()`

**Out of scope**:
- The decode thread push logic
- The FFT consumer path (already uses `pop_slice`)

## Steps

### Step 1: Check HeapCons API for pop_slice

Read the ringbuf crate docs or the existing usage at `player.rs:642` to confirm `pop_slice()` is available on `HeapCons` and its signature.

**Verify**: `cargo check` → exit 0

### Step 2: Replace element-by-element loop with pop_slice

Replace:
```rust
if let Ok(mut g) = rb.lock() {
    for sample in data.iter_mut() {
        *sample = g.try_pop().unwrap_or(0.0);
    }
}
```

With:
```rust
if let Ok(mut g) = rb.lock() {
    let popped = g.pop_slice(data);
    // Fill remaining with silence if ring buffer had fewer samples
    for sample in &mut data[popped..] {
        *sample = 0.0;
    }
}
```

**Verify**: `cargo check` → exit 0

### Step 3: Apply the same optimization to the decode thread push paths

Replace the element-by-element `try_push` loops at `player.rs:504-509` and `player.rs:527-532` with bulk push operations.

**Verify**: `cargo check` → exit 0
**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: play audio — no clicks/pops, audio quality identical

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -c "try_pop\|try_push" src/audio/player.rs` — reduced
- [ ] `plans/README.md` status row updated

## STOP conditions

- The `pop_slice` return value doesn't indicate how many samples were popped — check the API.
- Audio underruns increase — the bulk operation may behave differently on partial buffers.

## Maintenance notes

- The `pop_slice` method on `HeapCons` returns the number of elements actually popped. If fewer samples are available than the buffer size, the rest are filled with defaults (0.0 for f32).
