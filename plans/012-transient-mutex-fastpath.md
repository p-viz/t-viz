# Plan 012: Add fast-path early returns for transient_state Mutex

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/engine/frame.rs`

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14

## Why this matters

`transient_state` Mutex is locked unconditionally 3 times per frame (`frame.rs:127,170,183`) even when no hot-reload error exists and effects are not dirty. At 60fps this is 180 lock/unlock pairs/sec contending with the hot-reload watcher thread. Most frames have nothing to sync.

## Current state

- `src/engine/frame.rs:127` — `sync_effects_state()` locks to check `effects_dirty`
- `src/engine/frame.rs:170` — `decrement_hot_reload_timer()` locks (dev_mode branch)
- `src/engine/frame.rs:183` — `decrement_hot_reload_timer()` locks (non-dev_mode branch)

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/engine/frame.rs` — add fast-path checks before locking

**Out of scope**:
- The `TransientState` struct definition
- The hot-reload watcher logic

## Steps

### Step 1: Use an atomic bool for effects_dirty

In `TransientState` (`src/engine/state.rs`), change `effects_dirty: bool` to `effects_dirty: AtomicBool` (or add a separate atomic field). This allows checking without locking.

Alternatively, the simpler approach: since `decrement_hot_reload_timer` is called before `sync_effects_state`, and both lock `transient_state`, combine them into a single lock acquisition:

```rust
fn process_transient_state(&mut self) -> Option<String> {
    if let Ok(mut s) = self.transient_state.lock() {
        // Decrement timer
        if s.hot_reload_error_frames_remaining > 0 {
            s.hot_reload_error_frames_remaining = s.hot_reload_error_frames_remaining.saturating_sub(1);
            if s.hot_reload_error_frames_remaining == 0 {
                s.last_hot_reload_error.take();
            }
        }
        let error = s.last_hot_reload_error.clone();
        
        // Sync effects
        if s.effects_dirty {
            s.effects_dirty = false;
            // ... sync logic
        }
        
        error
    } else {
        None
    }
}
```

**Verify**: `cargo check` → exit 0

### Step 2: Replace separate calls with combined function

Replace the two separate calls at `frame.rs:45,47` with the single combined function.

**Verify**: `cargo check` → exit 0
**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: run with `--dev-mode` — hot-reload error display should work correctly

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -c "transient_state.lock" src/engine/frame.rs` — reduced from 3 to 1
- [ ] `plans/README.md` status row updated

## STOP conditions

- Hot-reload error display breaks — the combined function skips the error.
- Effects dirty flag is missed — presets don't update after hot-reload.

## Maintenance notes

- If new transient state fields are added, they should be handled in the combined function.
