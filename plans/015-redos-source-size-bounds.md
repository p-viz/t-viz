# Plan 015: Add source-size bounds to MilkDrop/GLSL transpiler to prevent ReDoS

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/shaders/milkdrop.rs src/shaders/transpile.rs src/shaders/loader.rs`
> If any file changed, verify the regex patterns at `milkdrop.rs:16-38` and
> `transpile.rs:77-132` match the excerpts below; on a mismatch, treat it as
> a STOP condition.

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: security
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

Multiple regex patterns in the MilkDrop transpiler use nested alternation groups that are vulnerable to catastrophic backtracking (ReDoS). The most notable is `RE_TEX2D_3` at `src/shaders/milkdrop.rs:17`:

```
\btex2D\s*\(\s*([^,()]+)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*\)\)
```

The nested `(?:[^()]+|\([^()]*\))*` pattern causes exponential backtracking on input with mismatched parentheses. Since these regexes are applied to untrusted shader source files loaded from the presets directory, an adversary who can place a `.milk` or `.glsl` file (e.g., via a downloaded preset pack) can craft a source file with a long string of mismatched parentheses that blocks the main thread for seconds.

Currently, shader source files have no size or content-length limit before being fed to regex engines.

## Current state

`src/shaders/loader.rs` loads shader files with `std::fs::read_to_string()` — no size check.

`src/shaders/milkdrop.rs`, lines 16–29:
```rust
static RE_TEX2D_3: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\btex2D\s*\(\s*([^,()]+)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*\)")
        .expect("RE_TEX2D_3: valid tex2D 3-arg pattern")
});
```

`src/shaders/transpile.rs`, lines 77–132 — 12 static regexes, several with nested patterns.

There's no limit on shader source size before regex processing. Legitimate presets are typically under 100KB.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all pass            |

## Scope

**In scope**:
- `src/shaders/loader.rs` — add a source size limit (e.g., 5MB) before reading the file
- `src/shaders/milkdrop.rs` — add a size check or timeout guard at the top of `translate_milkdrop_hlsl_to_glsl()`

**Out of scope**:
- Rewriting the vulnerable regex patterns (that's plan 013's scope)
- Adding a regex execution timeout (Rust's `regex` crate doesn't support timeouts natively)
- Adding any new dependencies
- Threading changes

## Git workflow

- Branch: `advisor/015-redos-source-size-bound`
- Commit message style: `security: add source-size bounds to shader transpiler to prevent ReDoS`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Add a source size check in the loader

In `src/shaders/loader.rs` (or the function that reads shader files), add a constant and check:

```rust
/// Maximum shader source size in bytes. Prevents ReDoS via pathologically
/// large preset files — legitimate presets are typically <100KB.
const MAX_SHADER_SIZE: u64 = 5 * 1024 * 1024;  // 5MB
```

Before `std::fs::read_to_string()`, add a file size check:
```rust
let metadata = std::fs::metadata(path)?;
if metadata.len() > MAX_SHADER_SIZE {
    return Err(/* appropriate error */);
}
```

The exact location depends on the loader's code structure. Look for `read_shader_source` or `load_shader_as_effect` functions.

**Verify**: `grep "MAX_SHADER_SIZE" src/shaders/loader.rs` shows the constant and check.

### Step 2: Add a size guard in the MilkDrop transpiler entry point

In `src/shaders/milkdrop.rs`, at the top of `translate_milkdrop_hlsl_to_glsl()`, add:

```rust
/// Reject source files larger than 5MB to prevent ReDoS via pathological input.
/// The regex engine (and Naga) can be forced into catastrophic backtracking on
/// adversarial input exceeding this threshold.
const MAX_MILKDROP_SOURCE_SIZE: usize = 5 * 1024 * 1024;
if source.len() > MAX_MILKDROP_SOURCE_SIZE {
    tracing::warn!(
        "MilkDrop source too large ({} bytes, max {}), skipping",
        source.len(),
        MAX_MILKDROP_SOURCE_SIZE
    );
    return Err("Source too large".to_string());
}
```

**Verify**: `grep "MAX_MILKDROP_SOURCE_SIZE\|Source too large" src/shaders/milkdrop.rs` shows the guard.

### Step 3: Do the same for the generic GLSL transpiler

In `src/shaders/transpile.rs`, at the top of `glsl_to_wgsl()` or `preprocess_for_naga()`, add a similar size check.

**Verify**: `grep "MAX_GLSL_SOURCE_SIZE\|Source too large" src/shaders/transpile.rs` shows the guard.

### Step 4: Build and test

```
cargo check
cargo test
```
→ Both exit 0, all tests pass.

## Test plan

Existing tests exercise the transpiler with small presets (<100KB). Run:
```
cargo test -- shaders
```
→ All pass. The guards should not trigger for any existing test or preset.

## Done criteria

- [ ] `src/shaders/loader.rs` has a size check before reading shader files (max 5MB)
- [ ] `src/shaders/milkdrop.rs` has a size guard at the start of `translate_milkdrop_hlsl_to_glsl()`
- [ ] `src/shaders/transpile.rs` has a size guard at the start of `glsl_to_wgsl()` or `preprocess_for_naga()`
- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] No files outside `src/shaders/` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The transpiler entry points don't match the expected function names/signatures
- Any existing test fails with "Source too large" (indicates a test preset exceeds 5MB — check its size first)

## Maintenance notes

5MB is generous — legitimate MilkDrop presets are typically under 100KB. If the project ever supports video-texture loading or large ISF presets, this limit may need adjustment. The size check is a defense-in-depth measure; plan 013 (regex consolidation) addresses the root cause. Do NOT remove the size check if plan 013 is executed — keep both as layered defenses.