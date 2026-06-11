# Plan 003: Clear global `G_MEGABUF` when a new MilkDrop preset is loaded

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 0b881e8..HEAD -- src/shaders/math_engine.rs src/shaders/milkdrop_rewriter.rs`
> If either file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: correctness
- **Planned at**: commit `0b881e8`, 2026-06-11

## Why this matters

The global `G_MEGABUF` hashmap (defined at `src/shaders/milkdrop_rewriter.rs:4-8`) persists across the entire process lifetime. All `MathEngine` instances share this single global hashmap via `read_gmegabuf`/`assign_gmegabuf` evalexpr custom functions. When preset A writes values to `gmegabuf` and preset B is loaded next, preset B sees preset A's stale data. This is contrary to MilkDrop/projectM semantics where `gmegabuf` is per-preset. Visually, it causes "ghost" rendering artifacts from one preset bleeding into another. The per-instance `megabuf` (created fresh per `MathEngine::new()` at `math_engine.rs:98`) does not have this problem — only the global `G_MEGABUF` does.

## Current state

Global megabuf declaration in `src/shaders/milkdrop_rewriter.rs:4-8`:

```rust
static G_MEGABUF: OnceLock<Mutex<HashMap<usize, f64>>> = OnceLock::new();

pub fn get_gmegabuf() -> &'static Mutex<HashMap<usize, f64>> {
    G_MEGABUF.get_or_init(|| Mutex::new(HashMap::new()))
}
```

Usage in `src/shaders/math_engine.rs:125-146`:

```rust
let read_gmegabuf_func = Function::new(|arg| {
    let args = get_args(arg);
    if args.len() != 1 {
        return Err(EvalexprError::CustomMessage("Expected 1 argument for read_gmegabuf".to_string()));
    }
    let idx = val_to_f64(&args[0])?.round() as usize;
    let val = get_gmegabuf().lock().unwrap_or_else(|e| e.into_inner()).get(&idx).copied().unwrap_or(0.0);
    Ok(Value::Float(val))
});
let _ = context.set_function("read_gmegabuf".into(), read_gmegabuf_func);

let assign_gmegabuf_func = Function::new(|arg| {
    let args = get_args(arg);
    if args.len() != 2 {
        return Err(EvalexprError::CustomMessage("Expected 2 arguments for assign_gmegabuf".to_string()));
    }
    let idx = val_to_f64(&args[0])?.round() as usize;
    let val = val_to_f64(&args[1])?;
    get_gmegabuf().lock().unwrap_or_else(|e| e.into_inner()).insert(idx, val);
    Ok(Value::Float(val))
});
let _ = context.set_function("assign_gmegabuf".into(), assign_gmegabuf_func);
```

The `MathEngine::new()` constructor at `math_engine.rs:263` does NOT clear `G_MEGABUF` (the per-instance `megabuf` IS created fresh at line 98, but the global one is not touched).

The `MathEngine::reinit()` method at line 323 explicitly preserves both megabufs (doc comment at line 318: "The megabuf and global megabuf are unaffected").

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all pass            |

## Scope

**In scope**:
- `src/shaders/math_engine.rs` — add `G_MEGABUF` clearing logic to `MathEngine::new()`.

**Out of scope**:
- `src/shaders/milkdrop_rewriter.rs` — do not change the `G_MEGABUF` declaration or `get_gmegabuf()` function.
- `src/shaders/math_context.rs` — no changes needed.
- Any changes to `reinit()` — its doc comment says megabuf is preserved; that behavior is intentional for hot-reload of the same preset.

## Steps

### Step 1: Add G_MEGABUF clearing to `MathEngine::new()`

In `src/shaders/math_engine.rs`, add a call to clear `G_MEGABUF` near the beginning of `MathEngine::new()` (around line 273, after the `let eqs = Equations { ... }` block). Import `get_gmegabuf` if needed — it's defined in `crate::shaders::milkdrop_rewriter` but may already be accessible.

The clearing code:

```rust
// Clear the global megabuf for this new preset instance
// so the new preset doesn't see stale data from previous presets.
get_gmegabuf().lock().unwrap_or_else(|e| e.into_inner()).clear();
```

Place this after the `use` / import setup but before the `Self { ... }` construction, ideally right after the `Self::build_asts(...)` call and before the `Self { ... }` block — for example, right before line 298 (`let custom_shape_states = ...`). The exact position doesn't matter as long as it runs once during construction, before any equation evaluation.

If there's no existing `use` import for `get_gmegabuf`, add it at the top of the file:

```rust
use crate::shaders::milkdrop_rewriter::get_gmegabuf;
```

Check the existing imports at the top of `math_engine.rs` first — it may already be imported via `use super::*` or similar. If `get_gmegabuf` is already accessible, skip the import step.

**Verify**: `cargo check` exits 0.

### Step 2: Run the test suite

**Verify**: `cargo test` exits 0, with no regressions. Pay attention to MilkDrop-related tests — those in `milkdrop.rs`, `math_engine.rs`, and `loader.rs` should all pass. The `G_MEGABUF` clearing should not affect test behavior because each test constructs its own `MathEngine` and expects a fresh global state.

## Test plan

No new tests needed — the existing MilkDrop tests implicitly verify that `MathEngine` construction works with cleared global state. However, the executor should verify that at least these test modules pass:

- `src/shaders/math_engine.rs` tests (13 test functions)
- `src/shaders/milkdrop.rs` tests (18 test functions)
- `src/shaders/loader.rs` tests

## Done criteria

Machine-checkable. ALL must hold:

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `grep -n "get_gmegabuf.*clear" src/shaders/math_engine.rs` returns at least one match (the clearing call exists)
- [ ] The clearing call is inside `MathEngine::new()` (not `reinit()` or any other method)
- [ ] No files outside the in-scope list are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The `G_MEGABUF` declaration at `src/shaders/milkdrop_rewriter.rs:4-8` has changed from the excerpt above.
- `cargo test` reports fewer passing tests after the change.
- Any file outside `src/shaders/math_engine.rs` is modified.
- `get_gmegabuf` is not importable from `math_engine.rs` (check the module tree: `math_engine.rs` is in `crate::shaders::math_engine`, `get_gmegabuf` is in `crate::shaders::milkdrop_rewriter`; both are children of `crate::shaders` so `use crate::shaders::milkdrop_rewriter::get_gmegabuf` should work).

## Maintenance notes

- If `reinit()` ever needs to also clear `G_MEGABUF` (e.g., for hot-reload where the new version of the same preset wants a clean slate), that's a separate decision — the current behavior (preserving megabuf across `reinit()`) is intentional for in-place preset hot-reload.
- The per-instance `megabuf` (`HashMap` at `math_engine.rs:98`) is already created fresh per `MathEngine::new()` and does not need this fix.