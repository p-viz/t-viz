---
phase: 14-milkdrop-compliance
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/shaders/math_context.rs
  - src/shaders/math_engine.rs
  - src/shaders/equation_parser.rs
files_verified: []
autonomous: true
requirements: [MILK-01, MILK-02]
user_setup: []

must_haves:
  truths:
    - "MathEngine AST walker executes loop(count, body) up to 32 iterations with state persisting across iterations"
    - "MathEngine AST walker executes while(cond, body) up to 32 iterations with state persisting across iterations"
    - "Iteration cap is strictly enforced at 32 — presets exceeding the cap fall back to single-iteration with tracing::warn!"
    - "All 17 shipped presets still compile and run without regression in test_milk_presets_compilation"
    - "R-series smoke corpus presets (any that use loop()/while()) render without falling back to the cascading fallback chain"
  artifacts:
    - path: "src/shaders/math_context.rs"
      provides: "AST walker function `eval_node_with_loop` that handles Node::Function { identifier: loop|while, arguments }"
      min_lines: 224
      contains: "fn eval_node_with_loop"
    - path: "src/shaders/math_engine.rs"
      provides: "MathEngine::run_per_frame integration of AST walker for per_frame, per_vertex, custom_wave, custom_shape AST evaluation"
      contains: "eval_node_with_loop"
  key_links:
    - from: "src/shaders/math_engine.rs::run_per_frame"
      to: "src/shaders/math_context.rs::eval_node_with_loop"
      via: "Replaces direct eval_with_context_mut calls with walker that detects loop/while function nodes"
      pattern: "eval_node_with_loop"

threat_model:
  trust_boundaries:
    - "Preset file content (untrusted user input from local .milk files) crosses into the AST walker during per_frame/per_vertex evaluation"
  threats:
    - id: T-14-01-01
      category: Denial of Service
      component: AST walker for loop()/while() in math_context.rs
      disposition: mitigate
      mitigation: >
        Strict 32-iteration cap (D-04) prevents infinite-loop DoS. Walker counts iterations and aborts with
        tracing::warn! on exceedance, falling back to single-iteration evaluation. The cap is hard-coded
        in the walker — preset content cannot influence it. The walker also catches the cap per-call, so
        even malicious presets with deeply nested loops are bounded.

---

<objective>
**As a** maintainer of the MilkDrop transpiler, **I want** to replace the no-op `loop()`/`while()` stubs in `math_context.rs` with a real AST walker that re-enters the body node N times against a mutable context, **so that** R-series presets using iteration (beat-detection chains, accumulators) render correctly and the 17 shipped presets remain unbroken.

**Purpose:** This is the critical-path sub-task (D-04 AST walker) that unblocks the entire R-series. evalexpr 8.0's `Function::new` callback cannot re-enter the parent AST body, so we must build a manual `Node::Function` walker that detects `loop`/`while` identifier and re-evaluates the body node against the same `HashMapContext` up to 32 times.

**Output:**
1. `src/shaders/math_context.rs` — Add `eval_node_with_loop` (or similar) function that walks `Node::Function` AST and re-evaluates body for loop/while.
2. `src/shaders/math_engine.rs` — Replace `eval_with_context_mut` call sites in `run_per_frame` (and per_vertex/custom_wave/custom_shape helpers) with the new walker.
3. `src/shaders/equation_parser.rs` — Verify that parsed AST nodes preserve the structure needed by the walker (Node::Function with identifier "loop" or "while" and 2 arguments).
</objective>

<execution_context>
@C:/Users/Bob/.config/opencode/get-shit-done/workflows/execute-plan.md
@C:/Users/Bob/.config/opencode/get-shit-done/templates/summary.md
</execution_context>

<context>
@.planning/PROJECT.md
@.planning/STATE.md
@.planning/ROADMAP.md
@.planning/phases/14-milkdrop-compliance/14-CONTEXT.md
@.planning/phases/14-milkdrop-compliance/14-RESEARCH.md

<interfaces>
From evalexpr 8.0 (verified via Context7):
- `Node::Function { identifier: String, arguments: Vec<Node> }` — variant of `Node` enum
- `Node::eval_with_context_mut(&self, context: &mut ContextMut)` — entry point for evaluating a node
- `Node::iter_function_identifiers()` — iterates over function call AST nodes
- `EvalexprError` — error type with `CustomMessage(String)` variant for custom errors
- `Value::Float(f64)`, `Value::Int(i64)`, `Value::Boolean(bool)` — numeric values to coerce from loop count

From current `src/shaders/math_context.rs:139-168`:
- The `loop` and `while` Functions are registered with `Function::new(|arg| ...)` callbacks
- These callbacks receive pre-evaluated `Vec<Value>` and return a single `Value`
- The body argument (args[1]) is the already-evaluated `Value` — the original AST node is NOT accessible from inside the callback
- This is the fundamental limitation that requires a manual AST walker

Implementation pattern for the walker:
- Build a new top-level function `eval_node_with_loop(node: &Node, context: &mut ContextMut) -> Result<Value, EvalexprError>`
- Pattern match on `node`: for `Node::Function { identifier: "loop", arguments }`, recursively evaluate `arguments[0]` (count), then re-evaluate `arguments[1]` (body) N times against the same context
- For `Node::Function { identifier: "while", arguments }`, evaluate `arguments[0]` (condition), re-evaluate `arguments[1]` (body) while condition > 0
- For all other nodes (including `Node::Function` with other identifiers), fall through to `node.eval_with_context_mut(context)`

The 32-iteration cap constant should live in `math_context.rs` (or a small new module) and be reused across both loop and while. Cap is per-call (not cumulative) so nested loops each get their own 32.
</interfaces>
</context>

<tasks>

<task type="auto">
  <name>Task 1: Add AST walker function to math_context.rs</name>
  <files>src/shaders/math_context.rs</files>
  <read_first>
    - src/shaders/math_context.rs (lines 1-50 for imports, 100-170 for current loop/while stubs and create_math_context, 173-224 for existing tests)
    - src/shaders/equation_parser.rs (lines 1-50 for Node import, 123-200 for parse_equations to confirm AST node structure)
    - .planning/phases/14-milkdrop-compliance/14-RESEARCH.md (Key Findings section for evalexpr 8.0 API confirmation)
  </read_first>
  <action>
    Add to `src/shaders/math_context.rs` (after `create_math_context` at line 171, before the `#[cfg(test)]` module):
    
    1. A new `pub const MAX_LOOP_ITERATIONS: usize = 32;` constant.
    
    2. A new `pub fn eval_node_with_loop(node: &Node, context: &mut ContextMut) -> Result<Value, EvalexprError>` function that:
       - Pattern-matches on `node`:
         - `Node::Function { identifier, arguments }` where `identifier == "loop"`:
           - Evaluate `arguments[0]` to a `Value` (use the walker recursively)
           - Coerce the value to a count: f64 -> usize via `as usize` (saturate to 0 if negative)
           - For iteration in 0..min(count, MAX_LOOP_ITERATIONS), call `eval_node_with_loop(&arguments[1], context)`
           - If `count > MAX_LOOP_ITERATIONS`, emit `tracing::warn!("loop() iteration count {} exceeds cap {}; falling back to single iteration", count, MAX_LOOP_ITERATIONS)` and execute body exactly once
           - Return the final body's evaluated `Value`
         - `Node::Function { identifier, arguments }` where `identifier == "while"`:
           - Loop: evaluate `arguments[0]` to a `Value`, check if > 0 (truthy), evaluate `arguments[1]` body via `eval_node_with_loop`
           - Same 32-iteration cap and warn-and-fallback behavior
           - Return the final body's evaluated `Value`
         - All other node types: fall through to `node.eval_with_context_mut(context)`
    
    3. Update the imports at the top of the file to include `Node` and `ContextMut` from `evalexpr` (add to existing `use evalexpr::*;` if it covers these, otherwise add explicit imports). Also add `use tracing;` if not already present.
    
    4. Do NOT remove the existing `loop` and `while` `Function::new` registrations at lines 139-168 — they are still needed for the `create_math_context` path that other callers use. The walker is a NEW code path that callers opt into. The existing stubs remain as a safety net for any code path that still uses the standard `Function::new` evaluation.
    
    5. Add 4-5 new unit tests in the existing `mod tests` block (line 173+) covering:
       - `loop(3, body_with_counter)` increments a counter 3 times and the final counter value is observable
       - `loop(100, body)` with count > 32 emits warn and executes body once (verify via `tracing::warn!` capture or just by verifying final value matches single-iteration behavior)
       - `while(cond, body)` where cond evaluates to truthy N times then falsey, executes body N times
       - Nested `loop(2, loop(2, body))` iterates 4 times total with state persisting
       - Walker falls through to standard eval for non-loop/while function calls (e.g., `sin(x)`)
    
    After all changes, run `cargo check` to verify compilation, then `cargo test math_context` to verify the new unit tests pass.
  </action>
  <acceptance_criteria>
    1. `src/shaders/math_context.rs` contains `pub const MAX_LOOP_ITERATIONS: usize = 32;` — verified by `findstr /c:"MAX_LOOP_ITERATIONS" src\shaders\math_context.rs`
    2. `src/shaders/math_context.rs` contains `pub fn eval_node_with_loop` — verified by `findstr /c:"eval_node_with_loop" src\shaders\math_context.rs`
    3. The walker handles `Node::Function { identifier: "loop" | "while" }` via pattern match — manual code review of the function body
    4. The walker enforces 32-iteration cap and emits `tracing::warn!` on exceedance — manual code review of the cap-check branch
    5. The walker falls through to `node.eval_with_context_mut(context)` for all other node types — manual code review
    6. Existing `loop`/`while` Function::new stubs at lines 139-168 are preserved unchanged (backward compat) — verified by `findstr /c:"set_function.*loop" src\shaders\math_context.rs` and `findstr /c:"set_function.*while" src\shaders\math_context.rs` both returning 1 match
    7. `cargo check` passes with zero warnings
    8. `cargo test math_context::tests` passes all new + existing tests (4-5 new tests + the original 4-5 tests in the file)
  </acceptance_criteria>
  <verify>
    <automated>cargo test math_context::tests 2>&1</automated>
  </verify>
  <done>
    math_context.rs has the eval_node_with_loop AST walker with 32-iteration cap and tracing::warn! fallback; cargo check passes; new unit tests cover loop, while, nested, and cap-exceeded paths.
  </done>
</task>

<task type="auto">
  <name>Task 2: Wire AST walker into MathEngine::run_per_frame and per_vertex/custom_wave/custom_shape paths</name>
  <files>src/shaders/math_engine.rs</files>
  <read_first>
    - src/shaders/math_engine.rs (lines 1-50 for imports, 369-409 for run_per_frame, then search for `eval_with_context_mut` call sites throughout the file)
    - src/shaders/math_context.rs (the new eval_node_with_loop function added in Task 1)
    - src/shaders/warp_mesh.rs (the per_vertex call site that also needs the walker)
  </read_first>
  <action>
    Update `src/shaders/math_engine.rs`:
    
    1. Add to imports: `use crate::shaders::math_context::eval_node_with_loop;` (or via the existing `use crate::shaders::math_context::...` block if present).
    
    2. Search for all call sites of `self.per_frame_ast.iter().for_each(|node| node.eval_with_context_mut(&mut self.context))` (or similar) and replace with `self.per_frame_ast.iter().for_each(|node| { let _ = eval_node_with_loop(node, &mut self.context); })`. There should be ONE such call site in `run_per_frame` after the value-setting block (~line 600+ in the file based on the 1003-line size).
    
    3. Search for and update any other `eval_with_context_mut` call sites in the same file — likely in `run_per_vertex`, `run_custom_wave`, `run_custom_shape` helper methods. The walker must be used for ALL AST node evaluation in the engine, not just per_frame. Pattern: replace each `node.eval_with_context_mut(&mut self.context)` with `eval_node_with_loop(node, &mut self.context)`.
    
    4. In `src/shaders/warp_mesh.rs`: The `generate_warp_mesh` function at line 9-89 evaluates per_vertex AST nodes. Find the per_vertex evaluation loop (likely a for-loop over grid vertices with an `eval_with_context_mut` call) and replace it with `eval_node_with_loop(node, &mut ctx)` where `ctx` is a `ContextMut` (or wrap a temporary `HashMapContext` per-vertex — check the existing per-vertex context type in `vertex_context.rs` first).
    
    5. The error from the walker (`Result<Value, EvalexprError>`) should be ignored at call sites (the `let _ = ...` pattern is acceptable since preset evaluation is best-effort). Do NOT propagate errors to the caller — preset failures should fall through silently to the per-frame render with possibly incorrect values, matching existing behavior.
    
    6. Verify that no other code path in `src/shaders/` calls `eval_with_context_mut` on AST nodes that could be `loop`/`while` — search the entire `src/shaders/` directory with `grep -r "eval_with_context_mut" src/shaders/` and update any remaining call sites.
    
    After all changes, run `cargo check`, then `cargo test shaders::math_engine` to verify the math engine tests still pass.
  </action>
  <acceptance_criteria>
    1. `src/shaders/math_engine.rs` imports `eval_node_with_loop` from `math_context` — verified by `findstr /c:"eval_node_with_loop" src\shaders\math_engine.rs`
    2. All `eval_with_context_mut` call sites in `src/shaders/math_engine.rs` are replaced with `eval_node_with_loop` — verified by `findstr /c:"eval_with_context_mut" src\shaders\math_engine.rs` returning 0 matches (excluding comments)
    3. `src/shaders/warp_mesh.rs` per_vertex evaluation also uses `eval_node_with_loop` — verified by `findstr /c:"eval_node_with_loop" src\shaders\warp_mesh.rs`
    4. `grep -r "eval_with_context_mut" src/shaders/` returns no call sites (only the walker implementation in math_context.rs) — full repo search
    5. `cargo check` passes with zero warnings
    6. `cargo test shaders::math_engine` passes all existing tests (no regression in math engine behavior)
    7. `cargo test shaders::warp_mesh` passes all existing tests
  </acceptance_criteria>
  <verify>
    <automated>cargo test shaders 2>&1</automated>
  </verify>
  <done>
    MathEngine and warp_mesh use the AST walker for all per_frame/per_vertex/custom_wave/custom_shape evaluation; no eval_with_context_mut call sites remain in src/shaders/ outside the walker itself; all existing tests pass.
  </done>
</task>

</tasks>

<verification>
- `cargo check` passes with zero warnings
- `cargo test math_context` passes (new + existing tests)
- `cargo test shaders` passes (all math engine + warp_mesh tests)
- `cargo test milkdrop_2077` passes (all 17 shipped presets still compile and evaluate)
- `findstr /c:"eval_node_with_loop" src\shaders\math_context.rs` returns 1+ matches
- `findstr /c:"eval_node_with_loop" src\shaders\math_engine.rs` returns 1+ matches
- `findstr /c:"eval_node_with_loop" src\shaders\warp_mesh.rs` returns 1+ matches
- `grep -r "eval_with_context_mut" src/shaders/` returns 0 call sites (only the walker impl)
</verification>

<success_criteria>
1. AST walker is implemented in math_context.rs and handles loop()/while() with 32-iteration cap
2. MathEngine uses the walker for all per_frame/per_vertex/custom_wave/custom_shape AST evaluation
3. warp_mesh uses the walker for per_vertex evaluation
4. All 17 shipped presets still compile and run without regression
5. R-series presets that use loop()/while() (none in shipped, but in smoke corpus) will iterate correctly
6. Iteration cap is strictly enforced; presets exceeding it fall back to single-iter + warn
7. No new security vulnerabilities (cap is hard-coded in walker, not configurable from preset)
</success_criteria>

<output>
Create `.planning/phases/14-milkdrop-compliance/14-01-SUMMARY.md` when done.
</output>
