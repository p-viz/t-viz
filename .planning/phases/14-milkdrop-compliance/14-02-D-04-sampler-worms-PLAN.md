---
phase: 14-milkdrop-compliance
plan: 02
type: execute
wave: 1
depends_on: []
files_modified:
  - src/shaders/milkdrop.rs
  - src/shaders/milkdrop_rewriter.rs
files_verified: []
autonomous: true
requirements: [MILK-03]
user_setup: []

must_haves:
  truths:
    - "All 3 shipped presets that use `sampler sampler_worms;` (MilkDrop2077.0003, .0008, .0009) compile and render without fallback"
    - "sampler_worms is aliased to sampler_noise_lq in the GLSL preamble — naga accepts the alias and no GLSL parse error is logged"
    - "Local `sampler sampler_worms;` declarations are stripped from the generated GLSL before preamble assembly"
    - "No regression: presets that don't use sampler_worms still compile and render identically"
  artifacts:
    - path: "src/shaders/milkdrop_rewriter.rs"
      provides: "New regex that strips local `sampler sampler_worms;` declarations from generated GLSL"
      contains: "static RE_SAMPLER_WORMS_DECL"
    - path: "src/shaders/milkdrop.rs"
      provides: "Preamble alias line: `#define sampler_worms sampler_noise_lq` (or equivalent) injected into the GLSL preamble builder"
      contains: "sampler_worms"
  key_links:
    - from: "src/shaders/milkdrop_rewriter.rs"
      to: "src/shaders/milkdrop.rs::generate_milkdrop_injection"
      via: "rewriter called before preamble assembly to strip local declarations"
      pattern: "rewrite_buffer_expressions"
    - from: "src/shaders/milkdrop.rs preamble"
      to: "sampler_noise_lq"
      via: "alias define injected alongside existing sampler_fw_main / sampler_noise_lq lines"
      pattern: "sampler_noise_lq"

threat_model:
  trust_boundaries: []
  threats:
    - id: T-14-02-01
      category: Spoofing
      component: sampler_worms alias in GLSL preamble
      disposition: accept
      rationale: >
        Aliasing sampler_worms to sampler_noise_lq has no security impact — both samplers read from
        the same noise texture, just under different names. This is a syntactic compatibility fix
        matching project-m precedent. No new trust boundary is crossed.

---

<objective>
**As a** user of R-series MilkDrop presets, **I want** presets that reference `sampler_worms` (e.g., `sampler sampler_worms;` declarations) to render correctly in t-viz, **so that** the 3 shipped presets in the 2077 series using this sampler work without falling back to the cascading fallback chain.

**Purpose:** Naga's GLSL→WGSL transpilation is strict on sampler names. The `sampler_worms` name (used in 3 of 17 shipped presets) is not declared in t-viz's sampler set, causing a GLSL parse error. The project-m precedent is to alias `sampler_worms` → `sampler_noise_lq` in the GLSL preamble and strip any local `sampler sampler_worms;` declarations. This is a low-risk, isolated fix.

**Output:**
1. `src/shaders/milkdrop_rewriter.rs` — Add a `LazyLock<Regex>` static that strips `sampler\s+sampler_worms\s*;` declarations.
2. `src/shaders/milkdrop.rs` — Add a `#define sampler_worms sampler_noise_lq` line in the GLSL preamble builder (around line 484-552 where `sampler_fw_main` and `sampler_noise_lq` defines already exist).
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
From `src/shaders/milkdrop_rewriter.rs` (existing `rewrite_buffer_expressions` function ~line 85-100):
- Pattern: declare `static RE_SOMETHING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"pattern").expect("..."))`
- Add a new static: `static RE_SAMPLER_WORMS_DECL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*sampler\s+sampler_worms\s*;\s*$").expect("RE_SAMPLER_WORMS_DECL: matches local sampler_worms declarations"));`
- Use `RE_SAMPLER_WORMS_DECL.replace_all(input, "")` or `.lines().filter(...)` depending on whether to remove just the declaration line

From `src/shaders/milkdrop.rs` preamble builder (lines 484-571):
- Existing defines include `sampler_fw_main` and `sampler_noise_lq` — the new alias should follow the same pattern:
  - Add a line `#define sampler_worms sampler_noise_lq` (or the GLSL-preprocessor-compatible equivalent)
  - The exact syntax depends on whether the preamble uses `#define` or another alias mechanism — check the existing lines for pattern
- The new line should be added to the SAME preamble string that gets emitted before the per_pixel/per_vertex code

Three presets use sampler_worms (verified in D-04 testing):
- presets/milk/MilkDrop2077.0003.milk:684
- presets/milk/MilkDrop2077.0008.milk:69
- presets/milk/MilkDrop2077.0009.milk:680
</interfaces>
</context>

<tasks>

<task type="auto">
  <name>Task 1: Add sampler_worms stripping regex in milkdrop_rewriter.rs and preamble alias in milkdrop.rs</name>
  <files>
    src/shaders/milkdrop_rewriter.rs
    src/shaders/milkdrop.rs
  </files>
  <read_first>
    - src/shaders/milkdrop_rewriter.rs (entire file — small, ~100 lines; the existing re_hex/re_char pattern shows the LazyLock style to follow)
    - src/shaders/milkdrop.rs (lines 480-575 for preamble construction; lines 819-830 for the q1 read pattern; lines 997-1010 for the q1 writeback — these are D-03 sites, do NOT modify in this plan)
    - presets/milk/MilkDrop2077.0003.milk line 684, presets/milk/MilkDrop2077.0008.milk line 69, presets/milk/MilkDrop2077.0009.milk line 680 (verify the exact `sampler sampler_worms;` syntax used)
  </read_first>
  <action>
    In **src/shaders/milkdrop_rewriter.rs**:
    1. Add to imports: `use std::sync::LazyLock;` (if not already present).
    2. Add file-level static: `static RE_SAMPLER_WORMS_DECL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*sampler\s+sampler_worms\s*;\s*\n?").expect("RE_SAMPLER_WORMS_DECL: matches local sampler_worms declaration line"));`
    3. Create a new public function `pub fn strip_sampler_worms_declarations(input: &str) -> String` that applies `RE_SAMPLER_WORMS_DECL.replace_all(input, "").to_string()` to the input string and returns the result.
    4. Export the new function from `src/shaders/mod.rs` (add `pub use milkdrop_rewriter::strip_sampler_worms_declarations;` to the mod.rs re-exports — check the existing module re-exports for the exact location).
    
    In **src/shaders/milkdrop.rs**:
    1. Find the GLSL preamble builder (function name likely `generate_milkdrop_injection` or `build_preamble` — read the file to confirm). The preamble currently includes defines for `sampler_fw_main` and `sampler_noise_lq`.
    2. Add a new line in the preamble string (before the per_pixel/per_vertex code emission): `#define sampler_worms sampler_noise_lq\n` (or the equivalent alias syntax matching the existing preamble style).
    3. In the same function or a wrapper, apply `strip_sampler_worms_declarations(&generated_glsl)` to the GLSL string AFTER the preamble is prepended but BEFORE the string is passed to Naga. Find the call site where generated GLSL is handed off to the transpiler (likely a `.replace(...)` chain or a function call to `transpile.rs`).
    4. Verify the change is in the SAME function that handles preset per_pixel/per_vertex code generation — not in a helper that only runs at preset parse time.
    
    5. AT THE END: run `cargo check` to verify compilation, then `cargo test milkdrop_2077` to verify the 3 affected presets still compile and the other 14 are unchanged.
  </action>
  <acceptance_criteria>
    1. `src/shaders/milkdrop_rewriter.rs` contains `static RE_SAMPLER_WORMS_DECL: LazyLock<Regex>` — verified by `findstr /c:"RE_SAMPLER_WORMS_DECL" src\shaders\milkdrop_rewriter.rs`
    2. `src/shaders/milkdrop_rewriter.rs` contains `pub fn strip_sampler_worms_declarations` — verified by `findstr /c:"strip_sampler_worms_declarations" src\shaders\milkdrop_rewriter.rs`
    3. `src/shaders/milkdrop.rs` contains the literal string `sampler_worms` (alias or stripping site) — verified by `findstr /c:"sampler_worms" src\shaders\milkdrop.rs`
    4. `src/shaders/mod.rs` re-exports `strip_sampler_worms_declarations` — verified by `findstr /c:"strip_sampler_worms_declarations" src\shaders\mod.rs`
    5. `cargo check` passes with zero warnings
    6. `cargo test milkdrop_2077` passes — all 17 presets still compile (3 of which now use sampler_worms successfully)
    7. Manual verification: `preset="presets/milk/MilkDrop2077.0003.milk"` runs without `sampler_worms` related GLSL parse error in stderr or `shader-errors.log`
  </acceptance_criteria>
  <verify>
    <automated>cargo test milkdrop_2077 2>&1</automated>
  </verify>
  <done>
    milkdrop_rewriter.rs has the strip_sampler_worms_declarations function with LazyLock regex; milkdrop.rs preambles the alias and calls the stripper; all 17 shipped presets compile; the 3 sampler_worms presets (0003, 0008, 0009) render without fallback.
  </done>
</task>

</tasks>

<verification>
- `cargo check` passes with zero warnings
- `cargo test milkdrop_2077` passes — all 17 presets still compile
- The 3 sampler_worms presets (0003, 0008, 0009) render without shader compilation errors
- No new sampler-related GLSL parse errors in `shader-errors.log` for the 3 affected presets
- The 14 non-sampler_worms presets are unaffected (regression check)
</verification>

<success_criteria>
1. sampler_worms is aliased to sampler_noise_lq in the GLSL preamble
2. Local `sampler sampler_worms;` declarations are stripped from generated GLSL before naga sees it
3. All 17 shipped presets still compile (3 of which use sampler_worms successfully)
4. No regression in the 14 presets that don't use sampler_worms
5. Code follows the existing LazyLock<Regex> pattern from v0.8
6. Hot-reload integration: changes apply on file watcher events (since the strip is at transpile time, hot-reload automatically covers it — verify by testing `--dev-mode` and editing a .milk file)
</success_criteria>

<output>
Create `.planning/phases/14-milkdrop-compliance/14-02-SUMMARY.md` when done.
</output>
