# Plan 025: Add tests for transport/{capabilities,grid,output}.rs

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: tests
- **Finding**: #23

## Why this matters

`src/transport/capabilities.rs`, `src/transport/grid.rs` (inside convert.rs),
and `src/transport/output.rs` contain subtle diffing and interval logic that
is untested. The `should_render` interval check and `write_grid` diffing are
especially prone to off-by-one errors.

## Scope

**In scope**:
- `src/transport/capabilities.rs` — test terminal capability detection
- `src/transport/convert.rs` — test `pixels_to_grid` edge cases (empty input, single pixel)
- `src/transport/output.rs` — test `should_render` interval logic

## Steps

### Step 1: Read the files

Understand the current API surface for each file.

### Step 2: Add tests to capabilities.rs

Test `Capabilities::detect()` with mock terminal vars.

### Step 3: Add edge case tests to convert.rs

Test `pixels_to_grid` with empty buffer, zero dimensions, single pixel.

### Step 4: Add tests to output.rs

Test `should_render` with various elapsed times and FPS settings.

### Step 5: Verify

- `cargo check` — exit 0
- `cargo test --lib transport` — all tests pass

## Done criteria

- At least 3 new tests across the 3 files
- All tests pass
- plans/README.md row updated
