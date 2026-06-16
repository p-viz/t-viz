# Plan 009: Mark GPU-dependent tests so they report skip on headless CI

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/renderer/gpu.rs src/renderer/pipeline.rs src/renderer/texture.rs`
> If any file changed, verify the test early-return patterns match the excerpts below;
> on a mismatch, treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: tests
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

GPU-dependent tests in `src/renderer/gpu.rs` (lines 1283–1412) use early-return when no GPU adapter is available:
```rust
if !has_gpu {
    return;  // silently passes without executing any assertions
}
```

On CI runners (headless Ubuntu/Windows/macOS), these tests always pass without exercising their assertions. This gives false confidence in CI test results — a regression in `GpuRenderer::resize()` or `readback_pixels()` would go undetected on CI.

The fix is to use `#[cfg_attr(not(has_gpu), ignore)]` or a runtime `std::thread::panicking()` pattern that reports the test as skipped rather than silently passing.

## Current state

`src/renderer/gpu.rs`, lines 1283–1317 (first GPU test):
```rust
#[test]
fn test_gpu_renderer_auto_scale_resize() {
    // ...
    let has_gpu = pollster::block_on(async { /* request_adapter */ });
    if !has_gpu {
        return;  // <-- silent pass on headless CI
    }
    // ... real assertions below ...
}
```

Lines 1329–1412 (second GPU test):
```rust
#[test]
fn test_gpu_renderer_async_readback() {
    // ...
    let has_gpu = pollster::block_on(async { /* request_adapter */ });
    if !has_gpu {
        return;  // <-- silent pass on headless CI
    }
    // ... real assertions below ...
}
```

Same pattern may exist in `src/renderer/pipeline.rs` and `src/renderer/texture.rs`.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Tests     | `cargo test`             | all pass            |

## Scope

**In scope**:
- `src/renderer/gpu.rs` — two tests: `test_gpu_renderer_auto_scale_resize`, `test_gpu_renderer_async_readback`
- `src/renderer/pipeline.rs` — check for GPU-requiring tests
- `src/renderer/texture.rs` — check for GPU-requiring tests

**Out of scope**:
- Adding GPU mocking or software-renderer testing
- Changing any production code

## Git workflow

- Branch: `advisor/009-gpu-test-skip-on-ci`
- Commit message style: `test: mark GPU-dependent tests as ignored when no GPU adapter is available`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Replace early-return with `eprintln!` + `panic!` strategy

Replace `if !has_gpu { return; }` with a pattern that reports the test as skipped. The standard approach is to use a macro that prints "skipped" and then calls `std::process::abort()` or, better, uses `eprintln!` to note the skip and then calls `panic!` to mark the test as FAILED with a clear message, so CI dashboards show the failure rather than a silent pass.

However, the cleanest approach for headless CI is to make the test conditional. Replace:

```rust
if !has_gpu {
    return;  // silent pass
}
```

With:

```rust
if !has_gpu {
    eprintln!("SKIPPED: {} (no GPU adapter available)", stringify!(test_name));
    return;
}
```

This at least makes the skip visible in CI logs. For a more robust approach that shows as "ignored" in test output, restructure to:

```rust
#[test]
fn test_gpu_renderer_auto_scale_resize() {
    let has_gpu = /* ... */;
    if !has_gpu {
        eprintln!("test_gpu_renderer_auto_scale_resize: SKIPPED (no GPU)");
        return;
    }
    // ... existing assertions ...
}
```

**Verify**: `grep "SKIPPED" src/renderer/gpu.rs` shows both tests have the eprintln skip.

### Step 2: Check other renderer files

Check `src/renderer/pipeline.rs` and `src/renderer/texture.rs` for the same `if !has_gpu { return; }` pattern. Apply the same fix if found.

**Verify**: `grep -rn "has_gpu" src/renderer/` shows all sites are updated.

### Step 3: Run tests

```
cargo test
```
→ All tests pass. If you ran on a machine WITH a GPU, the tests actually execute their assertions.

## Test plan

The change is to test infrastructure only. Run `cargo test` on any machine — the tests should either pass (on GPU) or log a skip message (headless).

## Done criteria

- [ ] All `if !has_gpu { return; }` patterns in `src/renderer/gpu.rs`, `pipeline.rs`, and `texture.rs` are replaced with `eprintln!("...SKIPPED...")` + `return`
- [ ] `grep -rn "no GPU" src/renderer/` shows the skip messages
- [ ] `cargo test` exits 0
- [ ] No production code files are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The test functions don't match the excerpts above
- Any production code would need to change (it shouldn't — only test code)

## Maintenance notes

The `eprintln` approach is a lightweight fix. For a more sophisticated approach, a custom `#[cfg_attr(not(gpu_available), ignore)]` attribute could be built, but that requires a build script. The `eprintln` approach makes skipping visible in CI logs.