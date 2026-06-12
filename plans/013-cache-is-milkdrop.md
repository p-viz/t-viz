# Plan 013: Cache `is_milkdrop` to eliminate duplicate Mutex lock per frame

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Finding**: #13

## Why this matters

`is_milkdrop()` is queried through two separate Mutex lock acquisitions per
frame: once at `src/engine/frame.rs:489` (to set MilkDrop-specific audio
features) and once inside `src/renderer/gpu.rs:838` (to choose bin layout
during render). Each lock acquisition clones the effect name and does an LRU
cache lookup. At 60 FPS, that's 120 redundant Mutex acquisitions per second
plus 120 unnecessary string operations.

## Current state

`src/engine/frame.rs:489-496`:
```rust
let effects = self.gpu_renderer.get_effects_clone();
let mut guard = effects.lock().unwrap_or_else(|e| e.into_inner());
if let Some(effects) = guard.as_mut() {
    let is_milkdrop = effects.get_or_compile_effect(...).is_milkdrop();
    if is_milkdrop {
        // set milkdrop-specific features
    }
}
```

`src/renderer/gpu.rs:838-841` (inside `render_frame`, under its own lock):
```rust
let is_milkdrop = registry.get_or_compile_effect(...).is_milkdrop();
```

Both paths call `get_or_compile_effect()` which does the same LRU lookup.

## Scope

**In scope**:
- `src/engine/frame.rs` — pass the `is_milkdrop` bool to `render_frame()`
- `src/renderer/gpu.rs` — accept the bool parameter, skip the second query

**Out of scope**:
- Restructuring the effects Mutex (finding #19, batch 5)
- Changing `get_or_compile_effect` itself

## Steps

### Step 1: Add `is_milkdrop` parameter to `render_frame`

Change `render_frame` signature in `src/renderer/gpu.rs` to accept an
`is_milkdrop: bool` parameter. Use it directly at line 838 instead of
re-querying.

### Step 2: Pass the bool from frame.rs

In `src/engine/frame.rs`, after the existing `is_milkdrop` query at line 489,
pass it to `self.gpu_renderer.render_frame(features, elapsed_secs, dt, is_milkdrop)`.

### Step 3: Verify

- `cargo check` — exit 0
- `cargo test --lib` — all tests pass

## Done criteria

- `render_frame` accepts `is_milkdrop: bool`
- No second `is_milkdrop()` call inside `render_frame`
- `cargo check` and `cargo test --lib` pass
- plans/README.md row updated
