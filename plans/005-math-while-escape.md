# Plan 005: Add wall-clock escape to while() loop in math_context

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/shaders/math_context.rs`
> If the file changed, verify the `while` branch (around line 153) still matches the
> excerpt below; on a mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

The `while()` implementation in the MilkDrop math engine evaluates `cond` and `body` up to `MAX_LOOP_ITERATIONS` (500,000) times per invocation (`math_context.rs:162`). If a `.milk` preset's per-frame equation has an always-true while condition, the main thread spins through 500k iterations of the body AST — each involving evalexpr evaluation. Even a moderate body can block for tens of milliseconds, causing visible frame drops at 60fps. Since this runs under the `effects` Mutex (`milkdrop_effect.rs:update()`), it also delays other rendering.

The `loop()` variant already handles this properly (controlled by caller-provided `n`). The `while()` variant only has the hard iteration cap — no time-based escape.

## Current state

`src/shaders/math_context.rs`, lines 153–169:
```rust
"while" => {
    if args.len() != 2 {
        return node.eval_with_context_mut(context);
    }
    let mut last = Value::Empty;
    for _ in 0..MAX_LOOP_ITERATIONS {
        let cond_value = eval_node_with_loop(&args[0], context)?;
        if !is_truthy(&cond_value) {
            break;
        }
        last = eval_node_with_loop(&args[1], context)?;
    }
    Ok(last)
}
```

`MAX_LOOP_ITERATIONS` is defined earlier in the file (line ~16):
```rust
const MAX_LOOP_ITERATIONS: u32 = 500_000;
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all pass            |

## Scope

**In scope**:
- `src/shaders/math_context.rs` — add a `tracing::warn!` log when the while loop reaches its cap, and add a wall-clock elapsed check as a second escape hatch.

**Out of scope**:
- Changing `MAX_LOOP_ITERATIONS`
- Touching the `loop()` variant (it's fine)
- Adding timeouts to the eval of individual expressions (too invasive)

## Git workflow

- Branch: `advisor/005-math-while-escape`
- Commit message style: `fix: add wall-clock escape to while() loop in math_context`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Add a timestamp at the start of the while branch

Add `let start = std::time::Instant::now();` after `let mut last = Value::Empty;` and before the `for` loop. Add a `const MAX_WHILE_DURATION_MS: u64 = 16;` at the top of the function or module scope (16ms ≈ 1 frame at 60fps). Add a time check inside the loop body that breaks if the wall-clock elapsed exceeds the limit, logging a warning.

The resulting code should look like:

```rust
"while" => {
    if args.len() != 2 {
        return node.eval_with_context_mut(context);
    }
    let mut last = Value::Empty;
    let start = std::time::Instant::now();
    for _ in 0..MAX_LOOP_ITERATIONS {
        let cond_value = eval_node_with_loop(&args[0], context)?;
        if !is_truthy(&cond_value) {
            break;
        }
        if start.elapsed().as_millis() > 16 {
            tracing::warn!(
                "while() loop exceeded 16ms wall-clock time at {} iterations",
                _
            );
            break;
        }
        last = eval_node_with_loop(&args[1], context)?;
    }
    Ok(last)
}
```

**Note**: Use `_` or a counter variable for the iteration count in the warning — you need to track iterations to log them. Either change the for loop to `for i in 0..MAX_LOOP_ITERATIONS` and use `i`, or use a separate counter.

**Verify**: `grep -A20 '"while"' src/shaders/math_context.rs` shows the updated code with the elapsed check.

### Step 2: Build and test

```
cargo check
cargo test
```
→ Both exit 0, all tests pass.

## Test plan

No new tests needed — the existing math_context tests cover the while loop behavior. Run `cargo test` to confirm no regression. If you want to add a test, model after the existing tests in `src/shaders/math_context.rs` (look for `#[test]` functions at the end of the file).

## Done criteria

- [ ] The `while` branch in `math_context.rs` includes a wall-clock elapsed check that breaks after ~16ms
- [ ] A `tracing::warn!` logs when the time-based escape triggers
- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] No files outside `src/shaders/math_context.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The `while` branch in `math_context.rs` does not match the excerpt above
- Any existing test fails after the change

## Maintenance notes

The 16ms threshold is a heuristic — it matches ~1 frame budget at 60fps. If the math engine is moved to a background thread, this timeout can be relaxed or removed. The warning helps diagnose MilkDrop presets with pathological while conditions even if the timeout never fires.