# Plan 018: Split `dynamic_effect.rs` by shader format

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat cf937ae..HEAD -- src/vis/dynamic_effect.rs src/vis/mod.rs`
> If either file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.
>
> **Prerequisite**: Plan 016 must be DONE. Run `cargo test` and confirm all baseline tests pass before starting.

## Status

- **Priority**: P3
- **Effort**: L
- **Risk**: HIGH
- **Depends on**: 016
- **Category**: architecture
- **Planned at**: commit `cf937ae`, 2026-06-11

## Why this matters

`src/vis/dynamic_effect.rs` is 2279 lines, managing ALL external shader formats in one struct: WGSL, ShaderToy GLSL, generic GLSL, MilkDrop (4-pass rendering), and ISF. Splitting by format makes each variant independently testable and maintainable.

## Scope

**In scope**:
- `src/vis/dynamic_effect.rs` — extract format-specific code into separate files
- `src/vis/wgsl_effect.rs` — new: WGSL effect
- `src/vis/shadertoy_effect.rs` — new: ShaderToy GLSL effect
- `src/vis/milkdrop_effect.rs` — new: MilkDrop effect
- `src/vis/isf_effect.rs` — new: ISF effect
- `src/vis/mod.rs` — update module exports

**Out of scope**:
- `src/vis/effect_trait.rs` — the `VisualEffect` trait is unchanged

## Steps

### Step 1: Create format-specific files

Create one file per format, each exporting a struct with a `render()` method.

### Step 2: Refactor `DynamicEffect` into an enum dispatcher

`DynamicEffect` becomes `pub enum DynamicEffect { Wgsl(WgslEffect), ShaderToy(ShaderToyEffect), ... }` that dispatches `VisualEffect` trait methods.

### Step 3: Move format-specific code from `dynamic_effect.rs`

Move blocks incrementally: WGSL first (simplest), then ShaderToy, then ISF, then MilkDrop. Run `cargo test` after each move.

**Verify**: `cargo check` and `cargo test` pass after each extraction step.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `dynamic_effect.rs` is at least 1000 lines shorter than before
- [ ] Format files exist: `wgsl_effect.rs`, `shadertoy_effect.rs`, `milkdrop_effect.rs`, `isf_effect.rs`
- [ ] `src/vis/mod.rs` exports the new modules

## STOP conditions

- Any test fails during intermediate extraction steps
- A format-specific file requires duplicating >50 lines of shared pipeline setup code — leave shared code in `DynamicEffect`