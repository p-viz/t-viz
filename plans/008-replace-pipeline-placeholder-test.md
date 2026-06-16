# Plan 008: Replace empty placeholder test in pipeline.rs

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/renderer/pipeline.rs`
> If the file changed, verify lines 174–177 still contain the empty placeholder test;
> on a mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: tests
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

`src/renderer/pipeline.rs:174-177` has a test with an empty body:
```rust
#[test]
fn test_pipeline_module_types_exist() {
    // Placeholder — verify module compiles and types are reachable
}
```
This inflates the test count with a guaranteed pass. It creates a misleading signal — 193 is reported but one of those tests never exercises anything. Either replace it with a meaningful assertion or remove it.

## Current state

`src/renderer/pipeline.rs`, lines 172–177:
```rust
#[cfg(test)]
mod tests {
    #[test]
    fn test_pipeline_module_types_exist() {
        // Placeholder — verify module compiles and types are reachable
    }
}
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Tests     | `cargo test -- pipeline` | all pass            |

## Scope

**In scope**:
- `src/renderer/pipeline.rs` — replace the empty placeholder test with a meaningful one

**Out of scope**:
- Adding GPU-dependent tests (would need a GPU adapter)
- Reorganizing the test module structure

## Git workflow

- Branch: `advisor/008-pipeline-test`
- Commit message style: `test: replace placeholder test in pipeline.rs with a format compatibility assertion`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Review what the module exports

Read `src/renderer/pipeline.rs` to understand which types and functions are public. The module likely exports pipeline creation helpers.

### Step 2: Replace the placeholder

Replace the empty test with a meaningful assertion about a format or type. Examples:
- Assert that a known texture format is valid
- Assert that a helper struct has expected size/alignment
- Assert that a function handles an edge case correctly

Since `pipeline.rs` works with wgpu types that require a GPU device to construct, a good meaningful test would be a compile-time or structural assertion:

```rust
#[test]
fn test_texture_format_size() {
    // A single RGBA8 pixel is 4 bytes
    use wgpu::TextureFormat;
    let format = TextureFormat::Rgba8UnormSrgb;
    let block_size = format.block_size();
    assert_eq!(block_size, Some(4), "Rgba8UnormSrgb should be 4 bytes per pixel");
}
```

**Verify**: `grep -A5 "fn test_texture_format_size" src/renderer/pipeline.rs` shows the new test.

### Step 3: Run tests

```
cargo test -- pipeline
```
→ The `test_pipeline_module_types_exist` test no longer appears. A new test name appears and passes.

## Test plan

The single replacement test is the test plan. Its verification is `cargo test -- pipeline` returning all pass.

## Done criteria

- [ ] `grep "Placeholder" src/renderer/pipeline.rs` returns no matches
- [ ] The test module contains at least one non-empty `#[test]` function
- [ ] `cargo test -- pipeline` exits 0
- [ ] No files outside `src/renderer/pipeline.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The placeholder test does not match the excerpt above
- The test module structure (lines 172–177) has changed

## Maintenance notes

The replacement test is a basic structural assertion. As GPU-dependent integration tests are added later, this module should get pipeline-creation tests that require a device.