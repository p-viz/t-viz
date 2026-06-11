# Plan 007: Remove dead `Seeking` state variant from `AppState` enum

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 753e3ed..HEAD -- src/engine/state.rs`
> If `state.rs` changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: correctness
- **Planned at**: commit `753e3ed`, 2026-06-11

## Why this matters

The `AppState::Seeking` variant was declared for a planned "Playing→Seeking→Playing" transition (see doc comment at `state.rs:13-14`), but no code ever sets the state to `Seeking`. If a future code path were to set it, the state machine would enter a terminal-like state: no `handle_inputs` or `run_loop` code branch handles `Seeking` explicitly, meaning visualization would silently halt. Removing the dead variant simplifies the state machine and eliminates the risk of an unhandled state being activated.

## Current state

`src/engine/state.rs:17-23`:

```rust
pub enum AppState {
    Loading,
    Playing,
    Paused,
    Seeking,
    Quitting,
}
```

The doc comment at lines 13-14 describes: `Playing → Seeking: seek initiated` and `Seeking → Playing: seek complete`, but the actual seek implementation at `app.rs` handles seek operations inline during `Playing` state without ever transitioning to `Seeking`.

Confirmation that `Seeking` is never set:

```
grep -rn "AppState::Seeking" src/    # Only the enum declaration itself
```

## Steps

### Step 1: Remove `Seeking` from the enum

In `src/engine/state.rs`, remove the `Seeking,` variant from the `AppState` enum. Also update the doc comment at lines 13-14 to remove the `Seeking` transition lines.

Change:

```rust
/// - Playing → Seeking: seek initiated
/// - Seeking → Playing: seek complete
```

to:

```rust
/// - Playing → Paused: pause requested
/// - Paused → Playing: resume requested
/// - Any → Quitting: quit requested
```

**Verify**: `cargo check` exits 0.

### Step 2: Check for exhaustive match sites

Any `match` on `AppState` that was exhaustive (covered all 5 variants) will now fail to compile because `Seeking` is removed. Rust's compiler will flag these, so simply run `cargo check` — it will fail if a match arm for `Seeking` exists.

Remove any `Seeking => ...` match arms in:
- `src/engine/state.rs` — any match on `AppState`
- `src/engine/app.rs` — any match on `AppState`
- Any other file that exhaustively matches `AppState`

**Verify**: `cargo check` exits 0.

### Step 3: Run test suite

**Verify**: `cargo test` exits 0 with all 125 tests passed.

## Test plan

The existing `engine::state::tests::test_previous_track_navigation` exercises state transitions. No new tests needed.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `grep -n "Seeking" src/engine/state.rs` returns zero matches
- [ ] No files outside the in-scope list are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- Any file outside `src/engine/state.rs` is modified (except if the compiler error forces a match arm removal in another file — that's expected).
- The state machine behavior changes (e.g., a test asserts a `Seeking`-related transition that was removed).

## Maintenance notes

If seek visualization (showing a progress bar while seeking) is ever implemented, `Seeking` can be re-added at that point with an actual handler code path.