# Phase 14: milkdrop-compliance - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-06-02
**Phase:** 14-milkdrop-compliance
**Areas discussed:** Compliance scope (R-series breadth), per_pixel execution model, q-var writeback mechanism, Loop/while safety cap, Preset failure handling

---

## Compliance scope (R-series breadth)

| Option | Description | Selected |
|--------|-------------|----------|
| Narrow: fix the 3 broken presets | Unblock only the 3 known-broken presets (sampler_worms in 0003/0008/0009) and any of the 17 presets hitting the 5 listed bugs. Smaller, faster phase. | |
| Medium: 17-shipped + 1-2 day R corpus | Cover all 17 shipped presets + the most common R-series feature surface. The 5 listed sub-tasks are the scope. | ✓ |
| Broad: project-m R-series parity | Match project-m R-series reference compliance. Multi-day, may surface bugs beyond the 5 listed sub-tasks. | |

**User's choice:** Medium: 17-shipped + 1-2 day R corpus (Recommended)

**Notes:** ROADMAP says "AST walker first (highest impact, unblocks the entire R-series)". User chose the middle ground: scope is the 5 listed sub-tasks + a representative R-series smoke corpus (not project-m parity). Sets a clear "done" criterion: 17 shipped presets work + a curated smoke set exercises each of the 5 sub-tasks.

---

## per_pixel execution model

| Option | Description | Selected |
|--------|-------------|----------|
| Mesh capture (current shape, cheaper) | Run per_pixel once per warp-mesh vertex (32x24 grid). Cheaper, approximate. | |
| True per-vertex pass (slower, accurate) | Render a fullscreen quad and run per_pixel in the fragment shader for every screen pixel. Adds one extra render pass. | ✓ |
| Hybrid: try mesh first, fall back to fragment | Detect at load time whether per_pixel writes to vertex-bound params and dispatch to the appropriate path. Adds branching and pipeline duplication. | |

**User's choice:** True per-vertex pass (slower, accurate)

**Notes:** Option label was "True per-vertex pass" but the description correctly identified this as a fragment-shader fullscreen quad (project-m semantics). The user picked accurate over fast. The "Specific Ideas" section in CONTEXT.md suggests reusing the warp stage's fullscreen quad with a per-fragment block to keep pipeline count low.

---

## q-var writeback mechanism

| Option | Description | Selected |
|--------|-------------|----------|
| Writeback at warp exit (simpler) | Transpile `q1 = expr` to local `var q1 = expr` (stack) AND emit a final block that writes the locals back to the q_vars uniform buffer before main() returns. Two storage paths. | |
| Fold reads into single var<uniform> | Refactor so the warp shader reads/writes q-vars via the existing var<uniform> q_vars binding directly (no stack locals). Single storage path. | ✓ |
| Two-stage: writeback in known locations | Add a third per-frame pass that runs q-var writes between per_frame and warp. Compensates for the limitation by running q-assignments in a dedicated stage. | |

**User's choice:** Fold reads into single var<uniform> (Recommended)

**Notes:** Cleanest approach, no writeback step, single storage path. Requires more transpilation work (regex rewrite of q1..q32 reads/writes in the warp shader to route through the uniform binding) but no runtime overhead. The `q_vars` field types are all `f32` so no type-coercion issues.

---

## Loop/while safety cap

| Option | Description | Selected |
|--------|-------------|----------|
| 32 (strict, fail-loud) | Match typical R-series usage (4-8 iterations for beat detection). Anything beyond 32 falls back to single-iteration + log warning. Safe. | ✓ |
| 1000 (project-m parity) | Match project-m's hard cap. Permissive. | |
| Configurable (CLI flag, default 1000) | Add `--loop-iter-cap` CLI flag. Adds config surface. | |

**User's choice:** 32 (strict, fail-loud)

**Notes:** Security concern noted in CONCERNS.md:141-149 (expression evaluator exposes arbitrary computation). Strict cap protects against runaway presets. Fall back to single-iteration (current behavior) rather than hard-fail — preserves visual effect with a log warning for diagnosis. Aligns with PROJECT.md's v0.8 pattern of Mutex poison recovery: prefer graceful degradation over hard failures.

---

## Preset failure handling

| Option | Description | Selected |
|--------|-------------|----------|
| Cascading fallback (current) | Keep GpuRenderer's existing fallback chain. Log to stderr but don't interrupt. shader-errors.log still captures errors. Silent fallback. | |
| Log + visible status line | Same cascading fallback, but also surface a one-line status in the info bar (`preset skipped: <reason>`). Less silent. | |
| Fail loud: refuse to load | Hard fail: refuse to load the preset, auto-advance. Immediate feedback but no fallback rendering. | |

**User's choice:** Cascading fallback as current but the visible status line in the info bar if running in --dev-mode

**Notes:** User chose a custom answer: keep cascading fallback as-is for default users (no UX disruption), but add the visible status line only in `--dev-mode`. This is the right tradeoff: production users get the smooth cascading fallback; developers get visibility for debugging. The `info_bar` module already has a status-line rendering path; this is a small addition.

---

## the agent's Discretion

- **Sub-task execution order** — ROADMAP states "AST walker first (highest impact, unblocks the entire R-series)". Planner should sequence accordingly.
- **Test strategy for the R-series smoke corpus** — Not discussed. Planner may add new integration tests or extend `test_milk_presets_compilation` as appropriate.
- **Hot-reload integration with the AST walker / per_pixel pass** — Not discussed. Plausibly needs to trigger re-transpilation, but the existing `HotReloadHandler` flow likely covers it.
- **How the loop/while AST walker re-enters the body for iteration** — Implementation detail (recursive `eval_with_context_mut` vs explicit iteration loop), not a vision-level choice. The walker must call `eval_with_context_mut` on the body AST node N times against the *same* `HashMapContext` for state to persist.

## Deferred Ideas

None — discussion stayed within phase scope. The 5 ROADMAP sub-tasks are the boundary; broader project-m parity, full R-series coverage, and architectural overhauls (e.g. rewriting the math engine in a non-evalexpr language) are out of scope and belong in their own future phases.
