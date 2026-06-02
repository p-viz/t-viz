---
phase: 14-milkdrop-compliance
plan: 03
type: execute
wave: 2
depends_on: [14-01]
files_modified:
  - src/shaders/milkdrop.rs
  - src/shaders/milkdrop_rewriter.rs
  - src/shaders/milkdrop_template.wgsl.in
  - src/vis/dynamic_effect.rs
files_verified: []
autonomous: true
requirements: [MILK-04]
user_setup: []

must_haves:
  truths:
    - "q1..q32 reads/writes in the warp shader route through `q_vars.qN` (the existing var<uniform> binding) — no separate `qN_uni` indirection layer"
    - "The per_frame CPU AST and the WGSL warp shader share one source of truth for q-var state"
    - "per_frame runs on CPU → writes to q_vars uniforms → GPU per_pixel/warp fragments read the same uniforms"
    - "All 17 shipped presets still compile and render identically (143 q1..q32 assignment references continue to work)"
    - "The cascading q1_uni → q1 → writeback boilerplate in milkdrop.rs (lines 819-826, 997-1005) is removed"
  artifacts:
    - path: "src/shaders/milkdrop_rewriter.rs"
      provides: "Two new LazyLock<Regex> statics: RE_Q_VAR_WRITE and RE_Q_VAR_READ that rewrite q1..q32 references in the warp shader to q_vars.qN"
      contains: "RE_Q_VAR_WRITE"
    - path: "src/shaders/milkdrop.rs"
      provides: "Removal of the q1..q32 read/writeback boilerplate (lines 819-826, 997-1005) and call to the new q-var rewriter"
      min_lines_reduction: 20
    - path: "src/vis/dynamic_effect.rs"
      provides: "Simplified q1..q32 upload to GPU uniform buffer (no per-iteration copy of q1..q32 to separate buffer; upload q_vars struct directly)"
      contains: "q_vars"
  key_links:
    - from: "src/shaders/milkdrop_rewriter.rs"
      to: "src/shaders/milkdrop_template.wgsl.in"
      via: "Rewriter transforms `q1 = expr` → `q_vars.q1 = expr` and `q1` (read) → `q_vars.q1` in the warp shader GLSL, matching the existing q_vars binding in milkdrop_template.wgsl.in lines 10-16"
      pattern: "q_vars.q"
    - from: "src/vis/dynamic_effect.rs::update"
      to: "src/shaders/milkdrop_template.wgsl.in::MilkDropUniforms"
      via: "Direct upload of MathEngine's q_vars state to the GPU uniform buffer (no per-var loop)"
      pattern: "queue.write_buffer.*q_vars"

threat_model:
  trust_boundaries: []
  threats:
    - id: T-14-03-01
      category: Tampering
      component: q-var regex rewriter
      disposition: mitigate
      mitigation: >
        The rewriter uses anchored patterns with negative lookbehind for `q_vars\.` to avoid
        double-rewriting (e.g., `q_vars.q1` should NOT become `q_vars.q_vars.q1`). The patterns
        use word boundaries `\b` to avoid matching `q123` as `q1` + `23`. Test corpus: the 143
        q1..q32 assignments in the 17 shipped presets — all must continue to work.

---

<objective>
**As a** maintainer, **I want** to refactor q1..q32 read/write indirection in the MilkDrop transpiler to use the existing `var<uniform> q_vars` binding directly, **so that** the per_frame CPU AST and the WGSL warp shader share one source of truth (no separate `q1_uni` indirection layer and no writeback step before warp exit).

**Purpose:** This is a "delete code" task (D-03). The current implementation in `src/shaders/milkdrop.rs:819-826` and `:997-1005` does `float q1 = q1_uni;` at function entry and `q1_uni = q1;` at function exit for each of q1..q32. D-03 removes this boilerplate and rewrites warp shader GLSL to read/write `q_vars.q1` etc. directly, matching the existing uniform binding at `milkdrop_template.wgsl.in:10-16`.

**Output:**
1. `src/shaders/milkdrop_rewriter.rs` — Two new `LazyLock<Regex>` statics and a new public function `rewrite_q_vars_in_warp` that transforms q1..q32 references in the warp shader.
2. `src/shaders/milkdrop.rs` — Remove the `q_uni` indirection boilerplate at lines 819-826 (read) and 997-1005 (writeback). Call the new rewriter at the appropriate point in the GLSL emission pipeline.
3. `src/vis/dynamic_effect.rs` — Simplify the q1..q32 upload to GPU by uploading the `q_vars` struct directly (or equivalent) instead of looping over q1..q32.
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
From `src/shaders/milkdrop_template.wgsl.in:10-16` (existing binding — DO NOT MODIFY the struct):
```wgsl
struct MilkDropUniforms {
    q1: f32, q2: f32, ..., q32: f32,
    // ... other fields
};
@group(0) @binding(25) var<uniform> q_vars: MilkDropUniforms;
```
The q1..q32 fields are at fixed offsets in the struct. The struct layout is already correct — D-03 just routes reads/writes through this binding instead of going through stack-local `q1` variables.

Regex patterns (must use `LazyLock<Regex>` per v0.8 pattern):
- **Write**: `regex::Regex::new(r"\b(q[1-9]|[12][0-9]|3[0-2])\s*=")` — matches `q1`..`q32` followed by `=` (assignment LHS)
- **Read**: `regex::Regex::new(r"(?<![.\w])(q[1-9]|[12][0-9]|3[0-2])(?!\w)")` — matches `q1`..`q32` as a whole word, with negative lookbehind for `.` (avoids `q_vars.q1` double-rewrite) and negative lookahead for word char (avoids `q123` matching `q1` + `23`)

The rewriter applies the write pattern FIRST (to mark assignments), then the read pattern (to mark reads). Order matters: if the read pattern runs first, `q1 = expr` would become `q_vars.q1 = expr` (correct), but if writes run first and use a placeholder substitution, reads must run on the post-write text. For simplicity: use a single combined approach where the rewriter does the full pattern match + replace in one pass.

Alternative simpler approach: maintain a function `rewrite_q_vars_in_warp(glsl: &str) -> String` that:
1. Iterates over lines (or uses a single regex with `replace_all` + a callback closure)
2. For each occurrence of `q1`..`q32` as a whole word, replace with `q_vars.q1`..`q_vars.q32`
3. Returns the transformed string

The `regex` crate's `Captures` API allows per-match replacement with logic:
```rust
RE.replace_all(input, |caps: &Captures| {
    let q = &caps[1];
    format!("q_vars.{}", q)
})
```

MathEngine stores q1..q32 in its `HashMapContext` as `Value::Float`. The `dynamic_effect.rs:793-797` upload currently loops over these and writes them to a separate uniform buffer slot. After D-03, the upload should be: iterate MathEngine's q1..q32 values, build a `MilkDropUniforms` struct (or write directly to the existing buffer), and queue one `write_buffer` call.

DO NOT modify the WGSL template — it already declares the binding correctly. DO NOT modify MathEngine's q1..q32 storage — it stays as the single source of truth on the CPU side.
</interfaces>
</context>

<tasks>

<task type="auto">
  <name>Task 1: Add q-var rewriter to milkdrop_rewriter.rs with LazyLock regexes]<]minimax[>[</name>
  <files>src/shaders/milkdrop_rewriter.rs</files>
  <read_first>
    - src/shaders/milkdrop_rewriter.rs (entire file — small, ~100 lines; pattern reference for LazyLock statics)
    - src/shaders/milkdrop_template.wgsl.in lines 10-16 (the existing q_vars binding that D-03 reuses)
    - src/shaders/milkdrop.rs lines 819-830 and 997-1010 (the q1_uni boilerplate to be removed in Task 2)
    - presets/milk/MilkDrop2077.0001.milk (sample preset with q1..q32 assignments — verify the patterns)
  </read_first>
  <action>
    In **src/shaders/milkdrop_rewriter.rs**:
    1. Add to imports: `use std::sync::LazyLock;` (if not already present), `use regex::Captures;` (if not already present).
    2. Add file-level static: `static RE_Q_VAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(q[1-9]|[12][0-9]|3[0-2])\b").expect("RE_Q_VAR: matches q1..q32 as whole word"));`
    3. Create a new public function:
       ```rust
       pub fn rewrite_q_vars_in_warp(input: &str) -> String {
           RE_Q_VAR.replace_all(input, |caps: &Captures| {
               let q = &caps[1];
               format!("q_vars.{}", q)
           }).to_string()
       }
       ```
    4. The negative lookbehind for `q_vars\.` is achieved by the fact that `rewrite_q_vars_in_warp` is called on warp shader code BEFORE the q_vars binding has been emitted in the preamble — so `q_vars.q1` doesn't exist in the input. If a subsequent rewriter pass could re-introduce `q_vars.qN`, that pass would need a negative lookbehind. For now, the simple `replace_all` is sufficient.
    5. Export the new function from `src/shaders/mod.rs`.
    6. Add 2-3 unit tests in the file's existing `mod tests` block:
       - `rewrite_q_vars_in_warp("q1 = 0.5;")` returns `"q_vars.q1 = 0.5;"`
       - `rewrite_q_vars_in_warp("x = q1 + q2;")` returns `"x = q_vars.q1 + q_vars.q2;"`
       - `rewrite_q_vars_in_warp("q123 = 1.0;")` is UNCHANGED (whole-word boundary, q123 is not q1)
       - `rewrite_q_vars_in_warp("q32 = q1;")` returns `"q_vars.q32 = q_vars.q1;"`
    7. Run `cargo test milkdrop_rewriter` to verify.
  </action>
  <acceptance_criteria>
    1. `src/shaders/milkdrop_rewriter.rs` contains `static RE_Q_VAR: LazyLock<Regex>` — verified by `findstr /c:"RE_Q_VAR" src\shaders\milkdrop_rewriter.rs`
    2. `src/shaders/milkdrop_rewriter.rs` contains `pub fn rewrite_q_vars_in_warp` — verified by `findstr /c:"rewrite_q_vars_in_warp" src\shaders\milkdrop_rewriter.rs`
    3. `src/shaders/mod.rs` re-exports `rewrite_q_vars_in_warp` — verified by `findstr /c:"rewrite_q_vars_in_warp" src\shaders\mod.rs`
    4. `cargo test milkdrop_rewriter` passes with the 2-3 new unit tests
    5. `cargo check` passes with zero warnings
  </acceptance_criteria>
  <verify>
    <automated>cargo test milkdrop_rewriter 2>&1</automated>
  </verify>
  <done>
    milkdrop_rewriter.rs has rewrite_q_vars_in_warp function with LazyLock regex; unit tests cover assignment, read, word boundary, and chained q-var cases.
  </done>
</task>

<task type="auto">
  <name>Task 2: Remove q1..q32 indirection in milkdrop.rs and call the rewriter in the warp shader path]<]minimax[>[</name>
  <files>src/shaders/milkdrop.rs</files>
  <read_first>
    - src/shaders/milkdrop.rs lines 815-835 (read boilerplate: `float q1 = q1_uni;` for each q1..q32)
    - src/shaders/milkdrop.rs lines 995-1010 (writeback boilerplate: `q1_uni = q1;` for each q1..q32)
    - src/shaders/milkdrop.rs (find the function that emits the warp shader GLSL — likely around line 758 for `re_lookup` and `re_var` references)
    - src/shaders/milkdrop_rewriter.rs (the new rewrite_q_vars_in_warp function from Task 1)
  </read_first>
  <action>
    In **src/shaders/milkdrop.rs**:
    1. Add to imports: `use crate::shaders::milkdrop_rewriter::rewrite_q_vars_in_warp;` (or use the re-exported path).
    2. Find the GLSL emission function for the warp shader (look for the function containing the `re_lookup` / `re_var` patterns from line 758-759 referenced in v0.8 research, or the function that emits the per_vertex/per_pixel warp code).
    3. Apply `rewrite_q_vars_in_warp` to the warp shader GLSL string AFTER per_frame code is emitted but BEFORE the string is passed to the GLSL→WGSL transpiler. The exact insertion point is the call to `transpile_milkdrop` or whatever function hands the GLSL to naga.
    4. REMOVE the read boilerplate at lines 819-826: delete the loop or block that emits `float q1 = q1_uni; float q2 = q2_uni; ... float q32 = q32_uni;` for each q-var. The q-var reads now come from `q_vars.q1` etc. directly.
    5. REMOVE the writeback boilerplate at lines 997-1005: delete the loop or block that emits `q1_uni = q1; q2_uni = q2; ... q32_uni = q32;` for each q-var. The q-var writes now go directly to `q_vars.q1` etc. (the uniform buffer).
    6. After removal, the warp shader no longer needs the `q1_uni`..`q32_uni` declarations in the preamble. Search for any remaining `q1_uni` references in the file and remove them.
    7. Run `cargo check` to verify compilation, then `cargo test milkdrop_2077` to verify all 17 presets still compile.
  </action>
  <acceptance_criteria>
    1. `src/shaders/milkdrop.rs` no longer contains the `float qN = qN_uni;` boilerplate (lines 819-826 area) — verified by `findstr /c:"q1_uni" src\shaders\milkdrop.rs` returning 0 matches
    2. `src/shaders/milkdrop.rs` no longer contains the `qN_uni = qN;` writeback (lines 997-1005 area) — same grep
    3. `src/shaders/milkdrop.rs` calls `rewrite_q_vars_in_warp` in the warp shader emission path — verified by `findstr /c:"rewrite_q_vars_in_warp" src\shaders\milkdrop.rs`
    4. `cargo check` passes with zero warnings
    5. `cargo test milkdrop_2077` passes — all 17 presets still compile and render (143 q1..q32 assignments continue to work)
    6. Net code change: `src/shaders/milkdrop.rs` line count decreases by 20+ lines (boilerplate removed)
  </acceptance_criteria>
  <verify>
    <automated>cargo test milkdrop_2077 2>&1</automated>
  </verify>
  <done>
    milkdrop.rs removes the q_uni indirection layer entirely; the warp shader GLSL uses q_vars.qN directly; all 17 shipped presets still compile and render.
  </done>
</task>

<task type="auto">
  <name>Task 3: Simplify q1..q32 upload in dynamic_effect.rs]<]minimax[>[</name>
  <files>src/vis/dynamic_effect.rs</files>
  <read_first>
    - src/vis/dynamic_effect.rs lines 785-810 (the current per_frame pipeline that reads MathEngine state and uploads to GPU)
    - src/vis/dynamic_effect.rs lines 255-270 (the MilkDrop uniform buffer initialization)
    - src/shaders/milkdrop_template.wgsl.in lines 10-16 (the q_vars struct layout — needed to ensure the upload matches the struct field order)
    - src/shaders/math_engine.rs (find the accessor for q1..q32 in the HashMapContext — likely `get_context_f64` or similar)
  </read_first>
  <action>
    In **src/vis/dynamic_effect.rs**:
    1. Find the per_frame upload code at lines 787-797 (the section that copies q1..q32 from MathEngine to the GPU uniform buffer). The current pattern is likely a loop `for i in 1..=32 { let q = format!("q{}", i); /* read from context, write to buffer */ }`.
    2. Replace the per-var loop with a single struct upload: build a `MilkDropUniforms` struct (or just the q1..q32 slice) from the MathEngine's `HashMapContext` values, then call `queue.write_buffer(&uniform_buffer, 0, &q_vars_bytes)` (or the equivalent single-shot upload).
    3. The exact upload pattern depends on how the uniform buffer is allocated and what slice/struct is passed to wgpu. The goal is ONE `write_buffer` call per frame for the q_vars data, replacing 32 individual `set_value`/`write_buffer` calls.
    4. Keep the rest of the per_frame upload code (time, frame, resolution, etc.) unchanged.
    5. Run `cargo check` to verify compilation, then `cargo test` (full suite) to verify no regression.
  </action>
  <acceptance_criteria>
    1. `src/vis/dynamic_effect.rs` per_frame upload uses a single `queue.write_buffer` call for q1..q32 — verified by manual code review of the changed block
    2. The 32 individual `q_uni` upload calls are removed — verified by `findstr /c:"q_uni" src\vis\dynamic_effect.rs` returning 0 matches
    3. `cargo check` passes with zero warnings
    4. `cargo test` passes the full test suite (no regression in any test)
  </acceptance_criteria>
  <verify>
    <automated>cargo test 2>&1</automated>
  </verify>
  <done>
    dynamic_effect.rs uploads q1..q32 to the GPU in a single write_buffer call per frame; the q_vars struct is the single source of truth shared between CPU and GPU; all tests pass.
  </done>
</task>

</tasks>

<verification>
- `cargo check` passes with zero warnings
- `cargo test` passes the full test suite (no regression)
- `cargo test milkdrop_2077` passes — all 17 presets still compile and render identically
- The q1..q32 read/writeback boilerplate in milkdrop.rs is removed (net -20+ lines)
- The q1..q32 upload in dynamic_effect.rs is consolidated to one write_buffer call
- The `q_vars.qN` reads/writes appear in the generated warp shader GLSL (verified by inspecting the transpiler output for a sample preset, e.g. MilkDrop2077.0001.milk)
- The per_frame CPU AST and the WGSL warp shader share one source of truth (no separate q_uni layer)
</verification>

<success_criteria>
1. q1..q32 reads/writes in warp shader route through `q_vars.qN` binding
2. The q_uni indirection layer in milkdrop.rs is completely removed
3. The q1..q32 upload in dynamic_effect.rs is consolidated to one write_buffer per frame
4. All 17 shipped presets still compile and render identically (143 q-var assignments work)
5. R-series presets that use q1..q32 in warp shaders will route through the same path
6. Net code reduction in milkdrop.rs of 20+ lines (boilerplate removed)
7. No regression in the math engine or renderer test suites
</success_criteria>

<output>
Create `.planning/phases/14-milkdrop-compliance/14-03-SUMMARY.md` when done.
</output>
