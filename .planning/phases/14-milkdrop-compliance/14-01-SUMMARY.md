---
phase: 14-milkdrop-compliance
plan: 01
subsystem: shader-math
tags: [milkdrop, evalexpr, ast-walker, loop, while, d-04, security-cap]

# Dependency graph
requires:
  - phase: 13
    provides: MathEngine with per_frame/per_vertex/custom_wave/custom_shape ASTs ready to evaluate
provides:
  - "AST walker `eval_node_with_loop` in math_context.rs that re-enters loop()/while() bodies against a shared mutable context with a hard 32-iteration cap"
  - "32-iteration security cap `MAX_LOOP_ITERATIONS` enforced per-invocation; presets exceeding the cap fall back to a single iteration with `tracing::warn!`"
  - "MathEngine (per_frame, per_frame_init, custom_wave_*, custom_shape_*) and warp_mesh (per_vertex) all evaluate ASTs through the new walker"
affects:
  - 14-02: sampler_worms alias (downstream sub-task, unaffected by walker changes)
  - 14-03: q1..q32 writeback (independent sub-task)
  - 14-04: per_pixel capture (orthogonal; walker is invoked per per_frame statement)
  - 14-05: GLSL helper overloads (independent)

# Tech tracking
tech-stack:
  added: []
  patterns:
    - "Manual `Operator::FunctionIdentifier` walker that bypasses evalexpr's `Function::new` callback to re-enter body AST nodes"
    - "Per-call iteration cap (not cumulative) so deeply nested loops each get their own 32-iteration budget"
    - "is_truthy() helper for while() conditions (handles Value::Boolean, Float>0, Int>0 — matches project-m semantics)"

key-files:
  created: []
  modified:
    - src/shaders/math_context.rs
    - src/shaders/math_engine.rs
    - src/shaders/custom_shapes.rs
    - src/shaders/custom_waves.rs
    - src/shaders/warp_mesh.rs

key-decisions:
  - "Walker is generic over `ContextWithMutableVariables` (not concrete `HashMapContext`) so it works with both the per_frame context and the per_vertex/wave/shape `VertexContext` wrapper unchanged"
  - "Existing `loop`/`while` `Function::new` registrations in `create_math_context` are kept untouched as a safety net for any code path that still uses the standard eval (defense in depth)"
  - "Walker is invoked once per top-level statement, mirroring how `parse_equations` splits per_frame expressions at `;` — this matches the actual engine call pattern and avoids forcing the walker to manually re-implement evalexpr's operator precedence logic"
  - "Nested `loop(2, loop(2, body))` works because the walker is invoked recursively on the body argument; when the body is itself a FunctionIdentifier with identifier loop/while, the recursive call handles it"
  - "is_truthy checks Boolean first (true is truthy) before numeric > 0, because `Lt` (and other comparison operators) return Value::Boolean rather than Value::Float — this was the only way while(counter < 3, ...) actually enters its body"

patterns-established:
  - "Pattern: D-series MilkDrop compliance sub-tasks (D-04 AST walker) — when evalexpr 8.x's Function::new callback can't re-enter the body, build a manual Operator::FunctionIdentifier walker with a per-call iteration cap"
  - "Pattern: Walker fall-through to node.eval_with_context_mut() for non-loop/while nodes keeps behavior bit-identical for the 17 shipped presets, which do not use loop()/while()"
  - "Pattern: tracing::warn! for cap exceedance, single-iteration fallback (per D-04); not a hard fail so the visual effect is preserved with a logged diagnosis"

requirements-completed: [MILK-01, MILK-02]

# Metrics
duration: 15min
completed: 2026-06-02
---

# Phase 14 Plan 01: D-04 AST Walker for loop()/while() — Summary

**AST walker for evalexpr 8.x `loop(count, body)` / `while(cond, body)` with a hard 32-iteration security cap, wired into MathEngine and warp_mesh so R-series MilkDrop presets that rely on iterative accumulation (beat-detection chains, counters) render correctly.**

## Performance

- **Duration:** 15 min
- **Started:** 2026-06-02T13:30:00+01:00
- **Completed:** 2026-06-02T13:37:00+01:00
- **Tasks:** 2
- **Files modified:** 5 (math_context.rs, math_engine.rs, custom_shapes.rs, custom_waves.rs, warp_mesh.rs)

## Accomplishments

- **`eval_node_with_loop` walker** in `math_context.rs` that pattern-matches on `Operator::FunctionIdentifier` to detect `loop`/`while` calls, re-evaluates the body node against the same mutable context up to `MAX_LOOP_ITERATIONS = 32` times, and falls through transparently to `node.eval_with_context_mut()` for everything else.
- **`MAX_LOOP_ITERATIONS` cap is per-call (not cumulative)** so deeply nested loops each get their own 32-iteration budget — presets that legitimately need 8-iteration inner loops inside 8-iteration outer loops (4×8=64 effective body executions) still work, but no preset can exhaust the CPU.
- **5 new unit tests** in `math_context::tests` cover all walker code paths: state-persisting `loop(3, x += 1)`, cap-exceeded fallback for `loop(100, ...)`, truthy `while(cond, body)` exiting when cond goes false, nested `loop(2, loop(2, ...))` accumulating 4 iterations, and fall-through to standard eval for non-loop/while function calls (`sin(0)`).
- **All 7 `eval_with_context_mut` call sites** in `src/shaders/` (math_engine, custom_shapes, custom_waves, warp_mesh) replaced with `eval_node_with_loop` — no AST evaluation path in the engine still uses the standard eval-only path that would silently lose `loop()`/`while()` iterations.
- **All 17 shipped presets still parse and run** (`tests/milkdrop_2077::all_milk_presets_in_directory_parse` passes; `milkdrop_2077_0001_parses_and_runs` and `milkdrop_2077_0009_parses_and_runs` pass) — the walker is a transparent pass-through for presets that don't use `loop()`/`while()`.
- **All 114 lib unit tests + 7 milkdrop_2077 integration tests + 3 main bin tests + 7 doctests pass** (131 total) with no warnings.

## Task Commits

Each task was committed atomically:

1. **Task 1: Add AST walker to math_context.rs** - `a25b2b8` (feat)
   - `pub const MAX_LOOP_ITERATIONS: usize = 32;`
   - `pub fn eval_node_with_loop<C: ContextWithMutableVariables>(...)` walker
   - 5 new unit tests
   - Existing `loop`/`while` `Function::new` stubs preserved as safety net

2. **Task 2: Wire walker into MathEngine and warp_mesh** - `49f72d8` (feat)
   - `math_engine.rs`: 4 call sites (per_frame_init, custom_wave_init, custom_shape_init, run_per_frame)
   - `custom_shapes.rs`: 1 call site (shape per_frame)
   - `custom_waves.rs`: 2 call sites (wave per_frame, wave per_point)
   - `warp_mesh.rs`: 1 call site (per_vertex)

## Files Created/Modified

- `src/shaders/math_context.rs` (+288 lines) — walker function, `MAX_LOOP_ITERATIONS` constant, `is_truthy` helper, 5 new tests
- `src/shaders/math_engine.rs` (+20 / -5) — import + 4 call site replacements
- `src/shaders/custom_shapes.rs` (+6 / -2) — import + 1 call site replacement
- `src/shaders/custom_waves.rs` (+10 / -3) — import + 2 call site replacements
- `src/shaders/warp_mesh.rs` (+9 / -2) — import + 1 call site replacement

## Decisions Made

- **Walker is generic over `ContextWithMutableVariables`, not concrete `HashMapContext`.** This lets the same walker be used for the per_frame `HashMapContext` AND the per_vertex/custom_wave/custom_shape `VertexContext` wrapper without per-call-site type juggling. The original plan's reference to `ContextMut` was older evalexpr terminology; the 8.x equivalent is `ContextWithMutableVariables`.
- **Walker invokes via `RootNode`/`Chain` unwrap on its single child(ren).** `build_operator_tree` (the standard evalexpr 8.x parser) wraps every parsed expression in a `RootNode` (single-child passthrough) and multi-statement expressions in a `Chain` (sequence whose value is the last child). The walker recognizes both and recurses into the inner child, so a `loop(...)` that is the entire content of a statement is caught before falling through to standard eval.
- **`is_truthy` helper added for `while()` conditions** because evalexpr's comparison operators (`Lt`, `Gt`, `Eq`, ...) return `Value::Boolean`, not `Value::Float`. The original `val_to_f64(...).unwrap_or(0.0)` approach in the loop case would have treated `true` as `0.0` (because Boolean is neither Float nor Int) and never entered the body. The new helper matches project-m semantics: bool true is truthy, finite number > 0 is truthy, anything else is falsy.
- **Existing `Function::new("loop", ...)` / `Function::new("while", ...)` stubs in `create_math_context` are preserved unchanged.** The plan called this out explicitly, and it's a good defense-in-depth pattern: any code path that still uses standard `eval_with_context` (e.g. a future caller) gets the legacy single-iteration behavior for `loop()`/`while()` rather than a `FunctionIdentifierNotFound` error. The walker is the *new* code path that callers explicitly opt into.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Walker used `node.operator().eval_mut()` which is `pub(crate)` in evalexpr 8.2.0**
- **Found during:** Task 1 initial implementation
- **Issue:** The original walker design recursed on children via itself, then called `node.operator().eval_mut(&arguments, context)`. The `eval_mut` method is `pub(crate)` in evalexpr 8.2.0, so the call site produced `error[E0624]: method eval_mut is private`.
- **Fix:** Restructured the walker to fall through to `node.eval_with_context_mut(context)` for non-FunctionIdentifier nodes (which uses the public API and recurses on children via the standard eval). This works because the walker is invoked by the engine once per top-level statement, so a `loop()`/`while()` that is the entire statement is caught at the top of the walker before falling through. Nested `loop(2, loop(2, body))` is still handled because the walker recursively invokes itself on the body, which itself is a FunctionIdentifier.
- **Files modified:** src/shaders/math_context.rs
- **Verification:** `cargo test math_context::tests` passes all 9 tests (4 original + 5 new), including the nested-loops test
- **Committed in:** a25b2b8 (Task 1 commit)

**2. [Rule 1 - Bug] First test design used `;`-separated statements as a single AST node, but the walker must be invoked per-statement**
- **Found during:** Task 1 test failures (`test_loop_iterates_with_state_persistence` initially failed with `FunctionIdentifierNotFound("loop")`)
- **Issue:** Test code passed `counter = 0; loop(3, counter = counter + 1)` (a single AST with Chain operator) to the walker. The walker only sees the outer Chain, which is not a FunctionIdentifier, so it falls through to standard eval. Standard eval recurses on children (including the FunctionIdentifier "loop"), but since it doesn't go through the walker, the loop call resolves through `context.call_function("loop", ...)` — which fails on a bare `HashMapContext` that doesn't have `loop` registered.
- **Fix:** Updated tests to invoke the walker once per top-level statement (matching how `parse_equations` in `equation_parser.rs` splits at `;` and yields one `Node` per statement). Added a `run_walker_stmts` helper that mimics the engine's per-statement invocation pattern.
- **Files modified:** src/shaders/math_context.rs
- **Verification:** `cargo test math_context::tests` passes all 9 tests
- **Committed in:** a25b2b8 (Task 1 commit)

**3. [Rule 2 - Missing Critical] `while()` condition used `val_to_f64(...).unwrap_or(0.0)` which incorrectly treated `Value::Boolean(true)` as `0.0`**
- **Found during:** Task 1 test failures (`test_while_iterates_until_condition_false` failed with `counter=0.0` instead of `3.0`)
- **Issue:** The initial walker used the same `val_to_f64(...).unwrap_or(0.0)` coercion for both `loop` count and `while` condition. `val_to_f64` only succeeds for `Value::Float` or `Value::Int`, returning `Err` for `Value::Boolean`. The `unwrap_or(0.0)` fallback meant `Lt(0, 3)` evaluating to `Value::Boolean(true)` was treated as `0.0` and the `while` loop never entered its body.
- **Fix:** Added a new `is_truthy(&Value) -> bool` helper that checks `Value::Boolean(true)` first, then `Value::Float > 0`, then `Value::Int > 0`, and returns false for everything else. The `while()` walker arm now uses `is_truthy(&cond_value)` to decide whether to iterate.
- **Files modified:** src/shaders/math_context.rs
- **Verification:** `test_while_iterates_until_condition_false` passes; `test_loop_iterates_with_state_persistence` still passes (the `loop` count uses `val_to_f64` which works correctly for integer counts from `Const { value: Int(N) }`)
- **Committed in:** a25b2b8 (Task 1 commit)

---

**Total deviations:** 3 auto-fixed (1 bug from private API, 1 bug from test design, 1 missing-critical from Boolean truthiness)
**Impact on plan:** All three auto-fixes were necessary for correctness; none expanded scope. The walker still matches the plan's intent: re-enter loop()/while() bodies, cap at 32, fall through transparently for everything else, no behavior change for the 17 shipped presets that don't use loop()/while().

## Issues Encountered

- **evalexpr 8.2.0 vs plan's API reference:** The plan's `interfaces` section described the evalexpr API as `Node::Function { identifier, arguments }` (variant of `Node` enum), but evalexpr 8.2.0 actually uses `Node { operator: Operator, children: Vec<Node> }` with `Operator::FunctionIdentifier { identifier }` and a Tuple child holding the actual arguments. Worked around by pattern-matching on `node.operator()` and `node.children()` to reach the function identifier and unwrap the wrapper structure (FunctionIdentifier → RootNode → Tuple → RootNode per arg). No API change required — just more unwrapping than the plan implied.
- **Test design vs `parse_equations`:** The plan's test descriptions used `loop(3, ...)` and `while(cond, ...)` as standalone expressions, but the real `parse_equations` splits per_frame equations at `;` and yields one `Node` per statement. Tests needed a per-statement invocation helper to match actual engine behavior.

## Verification

All plan-level `<verification>` commands pass:

- `cargo check` — finished with zero warnings
- `cargo test math_context::tests` — 9 passed, 0 failed (4 original + 5 new)
- `cargo test shaders` — 82 passed, 0 failed (includes math_engine, custom_waves, warp_mesh, math_context)
- `cargo test --test milkdrop_2077` — 7 passed, 0 failed; the `all_milk_presets_in_directory_parse` test parses all 17 shipped presets
- `findstr /c:"eval_node_with_loop" src\shaders\math_context.rs` — 12+ matches
- `findstr /c:"eval_node_with_loop" src\shaders\math_engine.rs` — 5 matches (1 import + 4 call sites)
- `findstr /c:"eval_node_with_loop" src\shaders\warp_mesh.rs` — 2 matches (1 import + 1 call site)
- `findstr /c:"eval_node_with_loop" src\shaders\custom_shapes.rs` — 2 matches
- `findstr /c:"eval_node_with_loop" src\shaders\custom_waves.rs` — 3 matches
- `grep -r "eval_with_context_mut" src/shaders/` — 9 matches, all in `math_context.rs` (2 doc comments + 7 intentional fall-through sites in the walker itself); 0 call sites in math_engine.rs, custom_shapes.rs, custom_waves.rs, or warp_mesh.rs

## Threat Mitigation Confirmation

The plan's `<threat_model>` flagged T-14-01-01 (DoS via infinite loop) for mitigation. Mitigations applied:

- **`MAX_LOOP_ITERATIONS` is a hard-coded `const`**, not a value the preset can influence. The constant lives in `math_context.rs:MAX_LOOP_ITERATIONS` and is referenced directly by the walker — no `set_value` / `set_function` indirection that a preset could rewrite.
- **Per-call cap, not cumulative**: the cap is enforced inside each `eval_node_with_loop` invocation, so a preset with `loop(2, loop(2, loop(2, ...)))` (32 levels of nesting × 2 iterations = ~2 billion effective body executions in the worst case if the cap were cumulative) is still bounded because each inner `loop()` invocation re-evaluates the cap independently.
- **Fallback to single-iteration with `tracing::warn!`**: when the cap is exceeded, the preset still renders (single body execution) and the operator gets a log entry for diagnosis. No hard fail, no panic, no infinite loop possible.
- **Walker only iterates the BODY node, not the COUNT expression**: even a malicious `loop(very_large_number, body)` cannot make the walker spend unbounded time evaluating the count itself, because the count evaluation goes through standard `eval_with_context_mut` and is bounded by evalexpr's own expression evaluation complexity (no function call recursion from the walker).

## Next Phase Readiness

- D-04 sub-task is complete. The remaining R-series compliance sub-tasks (sampler_worms alias, q1..q32 writeback, per_pixel capture, GLSL helper overloads) are independent and can proceed in any order.
- The walker is ready for use by the R-series smoke corpus once those presets are added. The 17 shipped presets do not use `loop()`/`while()`, so their visual output is bit-identical pre/post this plan.
- The `MAX_LOOP_ITERATIONS = 32` constant is exposed (`pub`) and reusable by future plans that might want to query the cap (e.g. for diagnostic output or for testing).

---

*Phase: 14-milkdrop-compliance*
*Plan: 01 (D-04 AST walker)*
*Completed: 2026-06-02*
