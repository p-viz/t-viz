# Plan 008: Replace `unwrap()` on 7 mutex locks with poison recovery

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 753e3ed..HEAD -- src/`
> If the codebase changed substantially since this plan was written, compare
> the "Current state" excerpts against the live code before proceeding; on
> a mismatch, treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: correctness
- **Planned at**: commit `753e3ed`, 2026-06-11

## Why this matters

The project has 7 sites that use `.lock().unwrap()` to acquire a `Mutex`. If the thread that last held the lock panicked, the mutex is poisoned — `unwrap()` will panic, taking down the application. The project already uses `unwrap_or_else(|e| e.into_inner())` at 18 other sites for poison recovery. These 7 stragglers are inconsistency: some were introduced later (after the initial poison-recovery pass) and some are in tests. Making them consistent means a decode-thread panic won't cascade into a main-loop crash.

## Current state

7 remaining `.lock().unwrap()` sites:

**`src/vis/dynamic_effect.rs:58`** — hot path (called per-frame during render):
```rust
let draw_calls = self.geom_draw_calls.lock().unwrap();
```

**`src/vis/dynamic_effect.rs:1215`** — hot path (called per-frame during MilkDrop render):
```rust
*self.milkdrop_geom_draw_calls.lock().unwrap() = self.geom_draw_calls.clone();
```

**`src/engine/app.rs:1070`** — hot path (called per-frame during rendering):
```rust
let mut guard = effects.lock().unwrap();
```

**`src/shaders/hot_reload.rs:454`** — test code only:
```rust
let mut s = state.lock().unwrap();
```

**`src/shaders/hot_reload.rs:463`** — test code only:
```rust
let mut s = state.lock().unwrap();
```

**`src/shaders/hot_reload.rs:476`** — test code only:
```rust
let mut s = state.lock().unwrap();
```

**`src/shaders/hot_reload.rs:485`** — test code only:
```rust
let mut s = state.lock().unwrap();
```

## Steps

### Step 1: Fix production code (3 sites)

Replace `.lock().unwrap()` with `.lock().unwrap_or_else(|e| e.into_inner())` at:

- `src/vis/dynamic_effect.rs:58`
- `src/vis/dynamic_effect.rs:1215`
- `src/engine/app.rs:1070`

For `dynamic_effect.rs:58`, the line currently reads:
```rust
let draw_calls = self.geom_draw_calls.lock().unwrap();
```
Change to:
```rust
let draw_calls = self.geom_draw_calls.lock().unwrap_or_else(|e| e.into_inner());
```

For `dynamic_effect.rs:1215`, the line currently reads:
```rust
*self.milkdrop_geom_draw_calls.lock().unwrap() = self.geom_draw_calls.clone();
```
Change to:
```rust
*self.milkdrop_geom_draw_calls.lock().unwrap_or_else(|e| e.into_inner()) = self.geom_draw_calls.clone();
```

For `app.rs:1070`, find the exact line — it will be similar pattern. Replace `.lock().unwrap()` with `.lock().unwrap_or_else(|e| e.into_inner())`.

**Verify**: `cargo check` exits 0.

### Step 2: Leave test-code sites as-is (4 sites)

The 4 `.lock().unwrap()` calls in `src/shaders/hot_reload.rs` at lines 454, 463, 476, 485 are inside `#[cfg(test)]` module. Test code should use `unwrap()` because a poisoned mutex in a test IS a test failure — you want the test to panic. **Do not change these.** They are intentionally different.

If this feels wrong, document it in a comment above the test module:
```rust
// Note: .lock().unwrap() is intentionally used here (not poison recovery)
// because a poisoned mutex in test code represents a real failure.
```

**Verify**: `cargo check` exits 0 (no change — just confirming).

### Step 3: Run test suite

**Verify**: `cargo test` exits 0.

**Verify**: `grep -n '\.lock()\.unwrap()' src/vis/dynamic_effect.rs src/engine/app.rs` returns zero matches (production code only).

**Verify**: The 4 test-site `.lock().unwrap()` calls in `hot_reload.rs` remain unchanged:
```
grep -n '\.lock()\.unwrap()' src/shaders/hot_reload.rs | head -4
```
Should show lines 454, 463, 476, 485 unchanged.

## Test plan

No new tests needed. The existing test suite verifies that the decode thread and main loop can operate concurrently.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0 with all 125 tests passed
- [ ] Zero `.lock().unwrap()` calls in production code (outside `#[cfg(test)]` modules)
- [ ] No files outside the in-scope list are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- Any test that was passing before now fails. (Production code change is purely additive — poison recovery → panic recovery — so no behavior change for non-poisoned mutexes.)
- A `.lock().unwrap()` is found in production code outside `dynamic_effect.rs` or `app.rs` (add it to scope).

## Maintenance notes

- All 18 existing `unwrap_or_else(|e| e.into_inner())` sites use the same pattern. New mutex lock sites should follow this pattern.
- Tests should continue to use `.unwrap()` — poison in test code is a real failure.