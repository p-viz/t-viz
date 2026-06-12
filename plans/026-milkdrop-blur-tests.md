# Plan 026: Add tests for milkdrop_effect.rs blur pass construction

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: LOW
- **Depends on**: 024
- **Category**: tests
- **Finding**: #32

## Why this matters

`src/vis/milkdrop_effect.rs` has blur pass construction logic (render_blurs)
that creates texture views and pipeline configurations. Bugs here silently
produce wrong visuals. With plan 024's test infrastructure in place, we can
now add structural tests for MilkDrop blur passes.

## Scope

**In scope**:
- `src/vis/milkdrop_effect.rs` — add tests for blur-related struct construction

**Out of scope**:
- Testing actual GPU rendering (requires Device)
- Testing visual output correctness

## Steps

### Step 1: Read milkdrop_effect.rs blur code

Find the blur pass types and construction logic.

### Step 2: Add structural tests

Test that blur-related types can be constructed and satisfy Send.

### Step 3: Verify

- `cargo check` — exit 0
- `cargo test --lib vis::milkdrop_effect` — tests pass

## Done criteria

- At least 2 tests for blur pass structure
- All tests pass
- plans/README.md row updated
