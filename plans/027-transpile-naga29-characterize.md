# Plan 027: Characterize and simplify transpile.rs post-Naga 29 upgrade

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 741e24f..HEAD -- src/shaders/transpile.rs src/shaders/mod.rs`
> If any in-scope file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: L
- **Risk**: MED
- **Depends on**: 021 (wgpu/naga upgrade to 29)
- **Category**: tech-debt
- **Planned at**: commit `741e24f`, 2026-06-12

## Why this matters

`src/shaders/transpile.rs` is 1220 lines containing 11 distinct workarounds
for Naga's GLSL frontend limitations. After upgrading from Naga 22→29, some
of these workarounds may now be handled natively. Reducing the rewriter:
- Cuts ~300-500 lines of complex character-level parsing code
- Removes fragile regex-based transformations that break on edge cases
- Makes the transpilation pipeline easier to maintain and extend
- Provides a test safety net for future Naga upgrades

## Current state

### The transpilation pipeline (3 stages)

```
GLSL input
  → preprocess_for_naga()     [transpile.rs:695-727]  — 10 rewrites
  → glsl_to_wgsl()            [transpile.rs:27-48]    — Naga parse + validate + emit
  → postprocess_wgsl()        [transpile.rs:730-819]  — ichannel stub → real WGSL
```

Separately, ISF format calls these **before** `preprocess_for_naga`:
- `extract_and_move_global_initializers()` — transpile.rs:933-1087 (155 lines)
- `ensure_all_paths_return()` — transpile.rs:821-931 (111 lines)

### The 11 workarounds to characterize

Each workaround exists because Naga 29's `glsl-in` frontend rejects a
specific GLSL construct. The characterization test will feed each construct
**directly** to Naga 29 (bypassing the preprocessor) to determine if it's
now accepted natively.

| # | Workaround | Lines | What it does |
|---|-----------|-------|-------------|
| W1 | `resolve_sampler2d_parameters` | 552-688 (137) | Strips `sampler2D` params from function signatures |
| W2 | `replace_texture_calls` | 360-454 (95) | Rewrites `texture(iChannelN,...)` → placeholder stubs |
| W3 | `postprocess_wgsl` | 730-819 (90) | Replaces stubs with real `textureSample` calls |
| W4 | `extract_and_move_global_initializers` | 933-1087 (155) | Moves `float x = expr;` from global scope to function body |
| W5 | `ensure_all_paths_return` | 821-931 (111) | Adds missing `return` to non-void functions |
| W6 | `rewrite_matrix_constructors` | 456-502 (47) | `mat2(v)` → `mat2(v.xy, v.zw)` |
| W7 | `normalize_version` | 285-289 (5) | `#version 300 es` → `#version 440 core` |
| W8 | strip `precision` | 709 | Removes `precision mediump float;` |
| W9 | `const int` → `#define` | 704-706 | Converts `const int N = 10;` to `#define N 10` |
| W10 | strip `texture2D` → `texture` | 712 | Legacy syntax replacement |
| W11 | strip `sampler2D` decls | 715-721 | Removes standalone + block sampler2D declarations |

### Key files

- `src/shaders/transpile.rs` — the rewriter (1220 lines)
- `src/shaders/mod.rs` — re-exports `glsl_to_wgsl`, `preprocess_for_naga`, etc.
- `src/shaders/shadertoy.rs:427-443` — ShaderToy transpilation pipeline
- `src/shaders/isf.rs:390-466` — ISF transpilation pipeline
- `src/shaders/milkdrop.rs:955-995` — MilkDrop transpilation pipeline

### Conventions

- Tests use `#[cfg(test)] mod tests { ... }` at end of file
- Test naming: `test_<function_name>_<scenario>`
- All tests run via `cargo test --lib`
- Format: `cargo fmt --all`
- Clippy: `cargo clippy --all-targets`

## Commands you will need

| Purpose | Command | Expected on success |
|---------|---------|---------------------|
| Build | `cargo check` | exit 0 |
| Tests | `cargo test --lib` | all pass |
| Clippy | `cargo clippy --all-targets` | exit 0 |
| Format | `cargo fmt --all -- --check` | exit 0 |

## Scope

**In scope**:
- `src/shaders/transpile.rs` — add characterization tests, then remove/simplify workarounds
- `src/shaders/mod.rs` — update re-exports if public API changes

**Out of scope**:
- `src/shaders/shadertoy.rs`, `src/shaders/milkdrop.rs`, `src/shaders/isf.rs` —
  format-specific rewrites (e.g. `inverse()`, mixed-type `max/min`) stay as-is
- Changing the `Diagnostic` type or `check_compatibility` API
- Changing the WGSL output format or the `fs_main` naming convention
- Performance optimization of the rewriter itself (separate concern)

## Git workflow

- Branch: `advisor/027-transpile-simplify`
- Commit per step: characterization tests first, then each removal separately
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Add Naga 29 characterization tests to transpile.rs

Create a `#[cfg(test)] mod tests` block at the bottom of `src/shaders/transpile.rs`.
These tests call Naga 29's GLSL frontend **directly** (via `glsl_to_wgsl()`) with
minimal GLSL snippets — no preprocessing — to determine if each workaround is
still necessary.

**Test snippets** (one per workaround):

```rust
// W1: sampler2D in function parameter
"uniform sampler2D tex; void main() { vec4 c = texture(tex, vec2(0.0)); }"

// W4: global initializer
"float x = 1.0; void main() { gl_FragColor = vec4(x); }"

// W5: non-void function missing return
"float foo() { float x = 1.0; } void main() { gl_FragColor = vec4(foo()); }"

// W6: matrix from single vector
"void main() { mat2 m = mat2(vec2(1.0, 0.0)); }"

// W7: ES version directive
"#version 300 es\nvoid main() { gl_FragColor = vec4(1.0); }"

// W8: precision statement
"precision mediump float; void main() { gl_FragColor = vec4(1.0); }"

// W9: const int used as array size
"const int N = 3; void main() { float a[N]; gl_FragColor = vec4(a[0]); }"

// W10: legacy texture2D
"uniform sampler2D tex; void main() { gl_FragColor = texture2D(tex, vec2(0.0)); }"
```

For each test, call `glsl_to_wgsl(snippet)` directly and record whether it
returns `Ok(_)` or `Err(_)`. A test that returns `Ok` means the workaround
is **no longer needed** (Naga 29 handles it natively). A test that returns
`Err` means the workaround is **still needed**.

**Verify**: `cargo test --lib -- transpile::tests::naga29_characterization` → all pass

### Step 2: Run characterization tests and classify results

After Step 1 compiles and runs, examine the test output. For each workaround:

- **Still needed**: Naga 29 returns `Err` — keep the workaround
- **Can remove**: Naga 29 returns `Ok` — mark for removal in Step 3
- **Needs investigation**: Naga 29 returns `Ok` but the workaround also
  does other work (e.g. W2+W3 are coupled) — check if the coupled pair
  can be simplified together

Expected likely outcomes based on Naga 29's known limitations:
- W7 (normalize_version): likely **still needed** — Naga requires desktop GLSL
- W8 (strip precision): likely **still needed** — precision is ES-only
- W4 (global initializers): **needs testing** — may now be supported
- W5 (ensure return): **needs testing** — may now be more lenient
- W6 (matrix constructors): **needs testing** — may now support `mat2(v)`
- W1/W2/W3 (texture pipeline): **likely still needed** — WGSL requires separate texture+sampler

Record the classification in a comment at the top of the test module.

**Verify**: The classification is documented. No code changes yet.

### Step 3: Remove confirmed-redundant workarounds

For each workaround classified as "can remove" in Step 2:

1. Remove the function/body from `preprocess_for_naga()` or `extract_and_move_global_initializers()`
2. Remove any helper functions/regexes used only by that workaround
3. Run `cargo test --lib` — all existing tests must still pass
4. Commit with message: `refactor(shaders): remove <workaround name> — Naga 29 handles natively`

**Verify**: `cargo test --lib` → all pass after each removal

### Step 4: Simplify coupled workarounds

If W2 (`replace_texture_calls`) + W3 (`postprocess_wgsl`) can be simplified:
- Check if Naga 29 can now handle `texture(sampler2D, uv)` directly
- If yes, remove the placeholder stub pattern and the postprocessing step
- If no (likely), leave the texture pipeline as-is

If W1 (`resolve_sampler2d_parameters`) can be removed:
- This is the largest single function (137 lines)
- If Naga 29 now accepts `sampler2D` function parameters, remove it
- Otherwise, leave it

**Verify**: `cargo test --lib` → all pass

### Step 5: Clean up and measure

1. Run `cargo fmt --all`
2. Run `cargo clippy --all-targets` — fix any new warnings
3. Count remaining lines in `transpile.rs` (should be <1220)
4. Run `cargo test --lib` — all pass including characterization tests
5. Update characterization tests: remove tests for removed workarounds,
   keep tests for remaining workarounds as regression guards

**Verify**:
- `cargo check` → exit 0
- `cargo test --lib` → all pass
- `cargo clippy --all-targets` → exit 0
- `cargo fmt --all -- --check` → exit 0

### Step 6: Update plans/README.md

Add plan 027 row to `plans/README.md` Batch 7 and mark DONE.

## Test plan

### New tests (Step 1)

Add to `src/shaders/transpile.rs` in a new `#[cfg(test)] mod tests` block:

| Test name | What it verifies |
|-----------|-----------------|
| `naga29_characterization_sampler2d_param` | Does Naga 29 accept `sampler2D` in function params? |
| `naga29_characterization_global_initializer` | Does Naga 29 accept `float x = 1.0;` at global scope? |
| `naga29_characterization_missing_return` | Does Naga 29 accept non-void functions without `return`? |
| `naga29_characterization_matrix_from_vec` | Does Naga 29 accept `mat2(vec2(1.0))`? |
| `naga29_characterization_es_version` | Does Naga 29 accept `#version 300 es`? |
| `naga29_characterization_precision` | Does Naga 29 accept `precision mediump float`? |
| `naga29_characterization_const_int_array` | Does Naga 29 accept `const int N = 3; float a[N];`? |
| `naga29_characterization_texture2d` | Does Naga 29 accept `texture2D()`? |

### Existing tests (regression)

All existing tests in `src/shaders/shadertoy.rs`, `src/shaders/milkdrop.rs`,
`src/shaders/isf.rs` must continue to pass. These test the full transpilation
pipeline end-to-end and will catch any regression from removing a workaround
that was still needed.

### Verification

- `cargo test --lib` → all pass (existing + new characterization tests)
- `cargo clippy --all-targets` → exit 0

## Done criteria

Machine-checkable. ALL must hold:

- [ ] Characterization tests exist and pass, documenting which workarounds Naga 29 handles natively
- [ ] Confirmed-redundant workarounds removed (if any)
- [ ] `transpile.rs` line count decreased (or unchanged if all workarounds still needed)
- [ ] `cargo check` → exit 0
- [ ] `cargo test --lib` → all 181+ tests pass
- [ ] `cargo clippy --all-targets` → exit 0
- [ ] `cargo fmt --all -- --check` → exit 0
- [ ] No files outside in-scope list modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- A characterization test shows Naga 29 accepts a construct that the
  existing tests rely on the workaround for — this means the workaround
  was doing MORE than just fixing that construct, and you must investigate
  before removing it.
- Removing a workaround causes any existing test to fail — the workaround
  was still needed despite the characterization test result (possible if
  the test snippet didn't exercise the full edge case).
- The code at the locations in "Current state" doesn't match the excerpts
  (the codebase has drifted since this plan was written).
- A step's verification fails twice after a reasonable fix attempt.

## Maintenance notes

- The characterization tests serve as a regression safety net for future
  Naga upgrades. When upgrading Naga again, re-run them to check if more
  workarounds become removable.
- If a workaround is removed and Naga is later downgraded, the removed
  workaround must be restored. The characterization tests document exactly
  which Naga version handles which construct.
- The texture pipeline (W1+W2+W3) is the most complex coupled system. Even
  if individual parts could be simplified, the coupling means they should
  be simplified together or not at all.
- Follow-up: After this plan, consider extracting the remaining workarounds
  into a `src/shaders/preprocess/` module for better organization.
