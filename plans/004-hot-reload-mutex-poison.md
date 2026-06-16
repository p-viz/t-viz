# Plan 004: Fix hot-reload silent failure on Mutex poisoning

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/shaders/hot_reload.rs`
> If the file changed, compare the three `if let Ok(mut s) = self.state.lock()` sites
> against the excerpts below; on any mismatch, treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

If any code panics while holding the `Arc<Mutex<TransientState>>`, that Mutex becomes poisoned. The hot-reload thread accesses this state at three sites using `if let Ok(mut s) = self.state.lock()` — which silently discards the `Err(PoisonError)` variant. After a poison event the hot-reload thread continues running and recompiling shaders on every file change, but:
- `effects_dirty` is never set (main loop never picks up changes)
- Error messages are never written to the info bar
- The error display countdown is never started

The user sees no indication that hot-reload is broken. This is confusing — music plays, GPU renders, but newly edited shaders never appear.

## Current state

Three sites in `src/shaders/hot_reload.rs` use the silent-discard pattern:

**Line 283-287** (`signal_effects_changed`):
```rust
fn signal_effects_changed(&self) {
    if let Ok(mut s) = self.state.lock() {
        s.effects_dirty = true;
    }
}
```

**Line 290-296** (`set_error_state`):
```rust
fn set_error_state(&self, shader_name: &str, error_message: &str) {
    if let Ok(mut s) = self.state.lock() {
        s.last_hot_reload_error = Some(error_message.to_string());
        s.hot_reload_error_frames_remaining = 120;
    }
    (self.write_error)(shader_name, error_message);
}
```

**Line 299-303** (`clear_error_state`):
```rust
fn clear_error_state(&self) {
    if let Ok(mut s) = self.state.lock() {
        s.last_hot_reload_error = None;
    }
}
```

The existing codebase already has the correct pattern in `src/vis/effect_registry.rs:11-13`:
```rust
fn lock_safe<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
```

This pattern is used ~22 times across the codebase. `TransientState` (defined in `src/engine/state.rs`) contains only error-display counters and flag bits — even a stale read from a recovered poison is safe.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |

## Scope

**In scope**:
- `src/shaders/hot_reload.rs` — three sites: `signal_effects_changed()`, `set_error_state()`, `clear_error_state()`

**Out of scope**:
- Any other `if let Ok(...)` on Mutex elsewhere in the codebase (there are ~20+ other sites that may or may not be correct — only the hot-reload ones are in scope)
- `TransientState` struct definition

## Git workflow

- Branch: `advisor/004-hot-reload-mutex-poison`
- Commit message style: `fix: recover from Mutex poison in hot-reload thread`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Fix `signal_effects_changed`

Replace `if let Ok(mut s) = self.state.lock()` with `let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner())` at `hot_reload.rs:284`.

After the change the function should read:
```rust
fn signal_effects_changed(&self) {
    let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
    s.effects_dirty = true;
}
```

**Verify**: `grep -A3 "fn signal_effects_changed" src/shaders/hot_reload.rs` shows the updated code.

### Step 2: Fix `set_error_state`

Replace `if let Ok(mut s) = self.state.lock()` with `let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner())` at `hot_reload.rs:291`.

**Verify**: `grep -A4 "fn set_error_state" src/shaders/hot_reload.rs` shows the updated code with `unwrap_or_else`.

### Step 3: Fix `clear_error_state`

Replace `if let Ok(mut s) = self.state.lock()` with `let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner())` at `hot_reload.rs:300`.

**Verify**: `grep -A3 "fn clear_error_state" src/shaders/hot_reload.rs` shows the updated code.

### Step 4: Verify the build

```
cargo check
```
→ exit 0

## Test plan

No new tests needed — the fix is purely mechanical (replacing a pattern that discards poison with one that recovers from it). Run `cargo test` to confirm no regression:
```
cargo test
```
→ All tests pass.

## Done criteria

- [ ] All three sites in `hot_reload.rs` use `unwrap_or_else(|e| e.into_inner())` instead of `if let Ok(...)`
- [ ] `grep "if let Ok(mut s) = self.state.lock()" src/shaders/hot_reload.rs` returns no matches
- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] No files outside `src/shaders/hot_reload.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The three sites in `hot_reload.rs` do not match the excerpts above (the file has drifted)
- `cargo check` fails
- Any site also uses additional logic between the lock and the access (e.g., a match statement)

## Maintenance notes

This fix uses `unwrap_or_else(|e| e.into_inner())` which is the established pattern in this codebase (see `effect_registry.rs:11-13`). If a reviewer prefers a `lock_safe` helper to be shared across all sites rather than inlined, that's a valid follow-up but out of scope here.