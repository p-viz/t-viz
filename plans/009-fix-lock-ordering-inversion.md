# Plan 009: Fix lock ordering inversion between main loop and hot-reload thread

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 753e3ed..HEAD -- src/engine/app.rs src/shaders/hot_reload.rs src/renderer/gpu.rs`
> If any of these files changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: MED
- **Category**: correctness
- **Planned at**: commit `753e3ed`, 2026-06-11

## Why this matters

Two threads acquire the same two `Mutex` locks (`EngineState` and `EffectRegistry`) in opposite orders:

- **Main loop** (app.rs `sync_effects_state`): locks `EngineState` → locks `EffectRegistry`
- **Hot-reload thread** (hot_reload.rs `handle_file_change`): locks `EffectRegistry` → locks `EngineState`

This is a textbook lock ordering inversion. If the main loop holds `EngineState` and the hot-reload thread holds `EffectRegistry` at the same time, both threads block forever waiting for the other lock. This would cause the visualizer to freeze (main loop stops) and the hot-reload thread to hang (file changes stop being processed). The freeze is indistinguishable from a crash — no frame updates reach the terminal.

## Current state

**Main loop path** in `src/engine/app.rs:454-473` (`sync_effects_state`):

```rust
fn sync_effects_state(&mut self) {
    if let Ok(mut s) = self.shared_state.lock() {       // Lock A: EngineState
        // ...
        self.state.total_presets = self.gpu_renderer.effect_count();  // → locks EffectRegistry
        self.gpu_renderer.activate_effect(self.state.current_preset); // → locks EffectRegistry
        // ...
    }  // Lock A dropped here
}
```

`effect_count()` at `src/renderer/gpu.rs:299-301`:
```rust
pub fn effect_count(&self) -> usize {
    self.effects.lock().unwrap_or_else(|e| e.into_inner())  // Lock B: EffectRegistry
        .as_ref().map_or(0, |r| r.len())
}
```

`activate_effect()` at `src/renderer/gpu.rs:311-315`:
```rust
pub fn activate_effect(&mut self, index: usize) {
    if let Some(ref mut registry) = *self.effects.lock().unwrap_or_else(|e| e.into_inner()) {
        // Lock B: EffectRegistry
        registry.activate(index);
    }
}
```

**Hot-reload thread path** in `src/shaders/hot_reload.rs:186-237` (`handle_file_change`):

```rust
if let Ok(mut guard) = self.effects.lock() {              // Lock B: EffectRegistry
    if let Some(registry) = guard.as_mut() {
        // ... update registry ...
        self.signal_effects_changed();                      // → locks EngineState
    }
}  // Lock B dropped here
```

`signal_effects_changed` at `hot_reload.rs:236-240`:
```rust
fn signal_effects_changed(&self) {
    if let Ok(mut s) = self.state.lock() {                  // Lock A: EngineState
        s.effects_dirty = true;
    }
}
```

**Lock ordering:**

| Thread | Order |
|--------|-------|
| Main loop | `EngineState` (A) → `EffectRegistry` (B) |
| Hot-reload | `EffectRegistry` (B) → `EngineState` (A) |

## Steps

The fix makes both threads acquire locks in the same order: **EngineState → EffectRegistry**. Since the main loop already uses this order, only the hot-reload thread needs to change.

### Step 1: Restructure `handle_file_change` to acquire `EngineState` first

In `src/shaders/hot_reload.rs`, the hot-reload thread acquires `self.effects` (B) at line 186 then calls `self.signal_effects_changed()` (→ locks EngineState A) at line 229.

**Strategy:** Signal "effects changed" BEFORE acquiring the effects lock. The boolean flag `effects_dirty` on `EngineState` is the only thing `signal_effects_changed` sets, and it's perfectly safe to set before the effects lock is acquired — the main loop reads it later during `sync_effects_state`.

**Changes in `handle_file_change`:**

1. **Move `self.signal_effects_changed()` before the effects lock block** (line 186). Place it right before the `if let Ok(mut guard) = self.effects.lock()` block. Since `signal_effects_changed` only modifies an `EngineState` boolean, it doesn't need the effects lock to be held.

From:
```rust
        // Update the registry and cache
        if let Ok(mut guard) = self.effects.lock() {
            if let Some(registry) = guard.as_mut() {
                // ... update registry ...
                self.signal_effects_changed();
            }
        }
```

To:
```rust
        // Signal that effects changed (EngineState lock first, matching main loop ordering)
        self.signal_effects_changed();

        // Update the registry and cache
        if let Ok(mut guard) = self.effects.lock() {
            if let Some(registry) = guard.as_mut() {
                // ... update registry ...
            }
        }
```

2. **Also move `set_error_state` / `clear_error_state` calls before the effects lock** if they're called inside the effects lock block. Check lines 225-228:

```rust
                if let Some(ref diag) = diagnostic {
                    self.set_error_state(&shader_source.name, &diag.human_readable());
                } else {
                    self.clear_error_state();
                }
                self.signal_effects_changed();
```

Change to:
```rust
                self.signal_effects_changed();

                if let Some(ref diag) = diagnostic {
                    self.set_error_state(&shader_source.name, &diag.human_readable());
                } else {
                    self.clear_error_state();
                }
```

3. **Also check `remove_file`** at line 287-300. It acquires Effects lock at 287 then calls `signal_effects_changed` at 293 and `clear_error_state` at 292. Apply the same pattern: move state-lock-acquiring calls before the effects lock.

From:
```rust
        if let Ok(mut guard) = self.effects.lock() {
            if let Some(registry) = guard.as_mut() {
                match registry.remove_effect(&name) {
                    Ok(idx) => {
                        tracing::info!("...");
                        self.clear_error_state();
                        self.signal_effects_changed();
                    }
```
To:
```rust
        self.clear_error_state();
        self.signal_effects_changed();

        if let Ok(mut guard) = self.effects.lock() {
            if let Some(registry) = guard.as_mut() {
                match registry.remove_effect(&name) {
                    Ok(idx) => {
                        tracing::info!("...");
                    }
```

**Verify**: `cargo check` exits 0.

### Step 2: Run test suite

**Verify**: `cargo test` exits 0 with all 125 tests passed. Pay particular attention to hot-reload tests:

- `hot_reload::tests::test_error_state_management`
- `hot_reload::tests::test_error_state_on_reload_failure`
- `hot_reload::tests::test_handle_file_change_not_preset`

## Test plan

The existing hot-reload and engine tests verify that setting error state and signaling effects-dirty works. The logic change is safe because:
- `signal_effects_changed()` only sets a `bool` on `EngineState` — it's idempotent and concurrency-safe
- `clear_error_state()`/`set_error_state()` only modify `EngineState` fields — also concurrency-safe
- The effects lock was never needed to protect these operations

A stress test would be ideal (hammer hot-reload while main loop renders) but is out of scope.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] Lock ordering confirmed: both threads now acquire `EngineState` before `EffectRegistry` (verify via code review)
- [ ] No files outside the in-scope list are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- A subtle dependency in the hot-reload path between the `effects` lock contents and the `EngineState` flags is discovered during review. Specifically: if `signal_effects_changed` is called BEFORE the effects are updated, the main loop's `sync_effects_state` might see `effects_dirty == true` but the effects haven't been updated yet. This is safe because `sync_effects_state` only calls `effect_count()` and `activate_effect()` which pull fresh data from the registry — the stale flag just means they read a slightly outdated registry, then the real update happens immediately after.
- Any test fails that was passing before.

## Maintenance notes

- Any new code path that acquires both the `EngineState` and `EffectRegistry` locks must use the established order: **EngineState first, EffectRegistry second**.
- The `effects_dirty` pattern is a coordination flag, not a transactional flag. Reading stale `dirty == true` is safe because the read is followed by re-reading current registry state.