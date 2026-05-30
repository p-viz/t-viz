# Phase 6: Documentation - Context

**Gathered:** 2026-05-30
**Status:** Ready for planning
**Source:** PRD Express Path (Phase 6 is a documentation-only phase)

<domain>
## Phase Boundary

Update all documentation files to accurately reflect the current state of the project after Phases 1-5 completed all refactoring and feature work.

Requirements: DOCS-01 (README.md), DOCS-02 (DEVELOPMENT.md), DOCS-03 (COMPATIBILITY.md)

</domain>

<decisions>
## Implementation Decisions

### Documentation Audit Approach
- **D-01:** Conduct a full audit of each doc file against the actual codebase to identify all discrepancies
- **D-02:** Fix all identified issues in a single pass per file to minimize review cycles
- **D-03:** Use `git diff` or code inspection to verify accuracy before committing

### README.md Updates Required
- **D-04:** Title "t-vis" → "t-viz" (typo fix)
- **D-05:** "Spectrgram" → "Spectrogram" (spelling fix)
- **D-06:** "2 WGSL shader effects" → list all 3 built-in effects: Equaliser Bars, Spectrogram, Glitch
- **D-07:** Add all missing CLI flags: --gain, --resolution, --grid, --transition-speed, --refresh-rate, --preset-interval, --dev-mode, --no-builtins
- **D-08:** Add mention of ShaderToy JSON preset format support
- **D-09:** Update feature list to reflect current state (multi-pass rendering via RenderGraph)

### DEVELOPMENT.md Updates Required
- **D-10:** Update project structure to reflect Phase 2 splitting (main.rs split, dynamic_effect.rs split, math_engine.rs split into multiple modules)
- **D-11:** Add all supported preset formats: .wgsl (native WGSL), .glsl/.frag/.fs (ShaderToy GLSL), .json (ShaderToy JSON with multi-pass), .milk (MilkDrop), .fs/.vs (ISF)
- **D-12:** Document RenderGraph-based rendering (if relevant to preset authors)

### COMPATIBILITY.md Updates Required
- **D-13:** Rewrite ShaderToy JSON section - Phase 5 implemented real multi-pass rendering via RenderGraph, so "Multipass Fallback" language is obsolete
- **D-14:** Document that ShaderToy Buffers A-D now work correctly through the RenderGraph pipeline
- **D-15:** Document that ISF multi-pass now works correctly (PASSINDEX, target routing)
- **D-16:** Update any outdated transpilation constraints if Phase 5 changes affected them

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Requirements & Project Context
- `.planning/REQUIREMENTS.md` — DOCS-01, DOCS-02, DOCS-03
- `.planning/ROADMAP.md` § Phase 6 — Success criteria, risks
- `.planning/STATE.md` — Prior phase decisions affecting documentation

### Phase 5 Completion Evidence
- `.planning/phases/05-multi-pass-features/05-CONTEXT.md` — RenderGraph framework details
- `.planning/phases/05-multi-pass-features/05-*-SUMMARY.md` — What was implemented

### Current Documentation Files (must read before editing)
- `README.md` — Current state with known issues
- `docs/DEVELOPMENT.md` — Current state with known issues
- `docs/COMPATIBILITY.md` — Current state with known issues

### Project Structure (for DEVELOPMENT.md update)
- `AGENTS.md` § architecture — Current module breakdown
- `src/` — Current source tree structure (split modules from Phase 2)

</canonical_refs>

<specifics>
## Specific Ideas

### README.md Priority Fixes
1. Title "t-vis" → "t-viz" (blocking typo)
2. "Spectrgram" → "Spectrogram" (blocking typo)
3. "2 WGSL shader effects" → "3 WGSL shader effects (Equaliser Bars, Spectrogram, Glitch)"
4. Add complete CLI reference table from AGENTS.md

### DEVELOPMENT.md Priority Fixes
1. Update project structure tree to reflect Phase 2 splitting
2. Add .json to preset format list
3. Add --dev-mode documentation

### COMPATIBILITY.md Priority Fixes
1. Remove/update "Multipass Fallback" section - this is no longer accurate after Phase 5
2. Document real ShaderToy multi-pass support
3. Document real ISF multi-pass support

</specifics>

<deferred>
## Deferred Ideas

- Any future features not in current codebase (out of scope for v1 docs)
- Performance optimization suggestions for preset authors
- Advanced RenderGraph usage (not needed for basic preset development)

</deferred>

---

*Phase: 06-documentation*
*Context gathered: 2026-05-30*