# Plan 002: Reduce Effects Mutex hold time in render_frame

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/renderer/gpu.rs src/engine/frame.rs`
> If any in-scope file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: MED
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-06-14
- **Issue**:

## Why this matters

The `effects` Mutex (`Arc<Mutex<Option<EffectRegistry>>>`) is held for the entire duration of `render_frame()` — from line 359 to line 861 in `gpu.rs`. This spans shader compilation checks, rendering of both old and new effects during crossfade, audio texture writes, and GPU command recording. During this window, background prefetch threads and the hot-reload file watcher are completely blocked from inserting compiled effects into the registry. On crossfade frames (30 frames at 60fps for a 500ms transition), this blocks prefetch for ~500ms, increasing the chance that the next preset switch will miss the cache and compile synchronously on the main thread.

## Current state

- `src/renderer/gpu.rs:359-362` — Mutex acquired at top of `render_frame()`
- `src/renderer/gpu.rs:369-386` — `get_or_compile_effect()` called to check `is_multi_pass` (may trigger compilation)
- `src/renderer/gpu.rs:408-412,469-473` — more `get_or_compile_effect()` calls during crossfade
- `src/renderer/gpu.rs:676` — `get_or_compile_effect()` in non-crossfade path
- `src/renderer/gpu.rs:687-694` — `bind_textures()` called (may create bind groups)
- `src/renderer/gpu.rs:856-858` — audio texture writes
- `src/renderer/gpu.rs:861` — `drop(registry_guard)` releases Mutex

The registry is needed for:
1. Looking up the active effect (one lookup at frame start)
2. Checking `is_multi_pass()` flag
3. Calling `get_or_compile_effect()` for crossfade old/new effects
4. Audio texture writes (these use effect metadata, not the registry itself)

The registry is NOT needed for:
- GPU command recording (render passes, encoder submit)
- The actual effect render/update/bind_texture calls (these use `&mut Box<dyn VisualEffect>` references)

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0, no errors   |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0, no warnings |
| Format    | `cargo fmt`                       | no changes          |

## Scope

**In scope**:
- `src/renderer/gpu.rs` — refactor `render_frame()` to minimize Mutex hold time

**Out of scope**:
- `src/vis/effect_registry.rs` — do not change the registry API
- `src/engine/frame.rs` — do not change the caller
- Any new features or abstractions beyond what's needed

## Steps

### Step 1: Resolve all effect references at frame start, then drop the Mutex

Restructure `render_frame()` to:

1. Lock the Mutex at line 359 (keep this)
2. Look up and resolve all needed effect references in a small block:
   - `is_multi_pass` flag (from crossfade new effect or active effect)
   - For crossfade: get `old_effect` and `new_effect` mutable references
   - For non-crossfade: get `active_effect` mutable reference
3. Store these in local variables within the lock scope
4. Drop the MutexGuard explicitly with `drop(registry_guard)` immediately after resolution (before line 388)
5. All subsequent code (update, bind_textures, render, render_blurs) uses the local references

The key change: the Mutex guard is held only long enough to resolve effect references (~microseconds), not for the entire render pipeline (~5-15ms).

For the `registry.active` assignment at the end (if any), re-acquire the lock briefly.

**Verify**: `cargo check` → exit 0
**Verify**: `cargo clippy -- -D warnings` → exit 0

### Step 2: Handle the is_multi_pass lookup for crossfade

Currently `gpu.rs:368-386` calls `get_or_compile_effect(crossfade.new_effect_index)` to check `is_multi_pass()`. After step 1, this should be done inside the lock scope as part of resolving the crossfade effects. The flow becomes:

```
let use_multi_pass = if let Some(ref crossfade) = self.crossfade {
    // Lock, resolve both effects, check is_multi_pass, store refs, drop lock
} else {
    // Lock, resolve active effect, check is_multi_pass, store ref, drop lock
};
```

**Verify**: `cargo check` → exit 0

### Step 3: Verify no other code path re-acquires the Mutex mid-frame

Check that `render_frame()` does not call any method that internally locks `self.effects`. The `bind_textures()` and `render()` methods operate on the effect directly, not through the registry. The only re-acquisition should be if `registry.active` needs updating at the end.

**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- Run existing test suite: `cargo test` — all pass
- Manual verification: run with `--dev-mode` and watch for hot-reload errors during rendering (should not appear since the Mutex is now briefly held)
- The change is purely a lock-scope reduction; no behavioral change

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -n "registry_guard" src/renderer/gpu.rs` shows the guard is dropped before line 400 (or wherever rendering begins)
- [ ] `plans/README.md` status row updated

## STOP conditions

- The MutexGuard cannot be dropped before rendering because some render method needs `&self.effects` — STOP and report.
- `get_or_compile_effect` is called after the Mutex is dropped — this would be a borrow error; STOP and report.
- Any existing test fails after the change.

## Maintenance notes

- If future effects need access to the registry during rendering (e.g., a render method that reads other presets), this refactor would need revisiting.
- The double-lock pattern in `sync_effects_state()` (`frame.rs:127`) and `activate_and_cache_effect()` (`app.rs:382`) is a separate concern addressed by other plans.
