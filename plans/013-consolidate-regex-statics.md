# Plan 013: Consolidate LazyLock<Regex> statics and replace trivially replaceable patterns

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/shaders/milkdrop.rs src/shaders/transpile.rs src/shaders/isf.rs src/shaders/milkdrop_rewriter.rs`
> If the files changed, compare the regex patterns against the excerpts below;
> on a mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: tech-debt
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

There are 43 `LazyLock<Regex>` statics across the shaders module, each compiled into a DFA (~100K–1MB each). Several are trivially replaceable with simpler operations, and several adjacent ones could be merged. While regex compilation is lazy (only on shader load, not per-frame), the count inflates binary size, startup latency, and makes the code harder to follow.

## Current state

The key regexes that should be consolidated are:

**In `src/shaders/milkdrop.rs:16-29`** — three separate regexes for the same function:
```rust
static RE_TEX2D_3: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\btex2D\s*\(\s*([^,()]+)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*\)")
});
static RE_TEX2D_2: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\btex2D\s*\(\s*([^,()]+)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*\)")
});
static RE_TEX2D_1: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\btex2D\s*\(\s*((?:[^()]+|\([^()]*\))*)\s*\)")
});
```

**In `src/shaders/milkdrop.rs:36-38`** — trivial alternation as regex:
```rust
static RE_VAR_LOOKUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(uv|uv_orig|d_uv|uv2|my_uv)\b")
});
```

**In `src/shaders/transpile.rs:77-132`** — 11 adjacent regexes for GLSL compatibility checking.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all pass            |

## Scope

**In scope**:
- `src/shaders/milkdrop.rs` — consolidate RE_TEX2D_1/2/3 into one, replace RE_VAR_LOOKUP with string ops
- `src/shaders/transpile.rs` — consolidate RE_PRECISION and RE_VERSION_DIRECTIVE with simpler checks

**Out of scope** (too risky, tightly coupled to parsing logic):
- The complex regexes in `transpile.rs` that are critical to GLSL→WGSL transpilation (RE_AMOD_SWIZZLE, RE_FUNC_DEF_SAMPLER2D, RE_DECL, RE_SWIZZLE_OP, etc.)
- Regexes in `isf.rs` and `milkdrop_rewriter.rs` — these are tightly coupled to their respective format parsers
- Tests — existing tests should cover the changes

## Git workflow

- Branch: `advisor/013-consolidate-regex-statics`
- Commit message style: `refactor: consolidate RE_TEX2D regexes and replace RE_VAR_LOOKUP with string ops`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Consolidate RE_TEX2D_1/2/3 into a single regex

In `src/shaders/milkdrop.rs`, replace the three separate LazyLock<Regex> with one that uses optional capture groups:

```rust
static RE_TEX2D: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\btex2D\s*\(\s*([^,()]*?)(?:\s*,\s*((?:[^()]+|\([^()]*\))*?))?(?:\s*,\s*((?:[^()]+|\([^()]*\))*?))?\s*\)")
        .expect("RE_TEX2D: valid tex2D pattern")
});
```

Then update the call sites (search for each of `RE_TEX2D_1`, `RE_TEX2D_2`, `RE_TEX2D_3`) to use `RE_TEX2D` and check which capture groups matched. Each capture group is `Option<String>` when the argument was optional.

**Verify**: `grep "RE_TEX2D_1\|RE_TEX2D_2\|RE_TEX2D_3" src/shaders/milkdrop.rs` returns no matches.

### Step 2: Replace RE_VAR_LOOKUP with simple string checks

In `src/shaders/milkdrop.rs`, replace:
```rust
static RE_VAR_LOOKUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(uv|uv_orig|d_uv|uv2|my_uv)\b")
        .expect("RE_VAR_LOOKUP: valid uv variable pattern")
});
```

With a helper function:
```rust
fn is_uv_variable(name: &str) -> bool {
    matches!(name, "uv" | "uv_orig" | "d_uv" | "uv2" | "my_uv")
}
```

Then replace every call site that uses `RE_VAR_LOOKUP.is_match(...)` with `is_uv_variable(...)`.

**Verify**: `grep "RE_VAR_LOOKUP" src/shaders/milkdrop.rs` returns no matches.

### Step 3: Replace simple string-matching regexes in transpile.rs

In `src/shaders/transpile.rs`, replace `RE_PRECISION` and `RE_UNIFORM_SAMPLER_ICHANNEL` with string operations where possible:

`RE_PRECISION` matches `\bprecision\s+\w+\s+\w+\s*;` — this can be replaced with `line.trim_start().starts_with("precision") && line.ends_with(';')`.

`RE_UNIFORM_SAMPLER_ICHANNEL` matches `uniform sampler2D iChannel<N>;` — this can be replaced with `line.contains("uniform sampler2D iChannel")`.

**Verify**: `grep "RE_PRECISION\|RE_UNIFORM_SAMPLER_ICHANNEL" src/shaders/transpile.rs` returns no matches.

### Step 4: Build and test

```
cargo check
cargo test -- shaders
```
→ Both exit 0, all shader tests pass.

## Test plan

The existing test suites in `milkdrop.rs` (18 tests), `transpile.rs` (6 tests), and `shadertoy.rs` (13 tests) cover the regex behavior. Run:
```
cargo test -- shaders
```
→ All pass.

## Done criteria

- [ ] `RE_TEX2D_1`, `RE_TEX2D_2`, `RE_TEX2D_3` are replaced by a single `RE_TEX2D` in `milkdrop.rs`
- [ ] `RE_VAR_LOOKUP` is removed in favor of a `is_uv_variable()` helper in `milkdrop.rs`
- [ ] `RE_PRECISION` and `RE_UNIFORM_SAMPLER_ICHANNEL` are replaced by string operations in `transpile.rs`
- [ ] `cargo test -- shaders` exits 0
- [ ] `cargo check` exits 0
- [ ] No files outside `src/shaders/milkdrop.rs` and `src/shaders/transpile.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The regex patterns don't match the excerpts above (the files have shifted)
- Any shader test fails — stop immediately and analyze which capture-group semantics changed
- The consolidated RE_TEX2D regex doesn't correctly match all three argument-count variants (1-arg, 2-arg, 3-arg)

## Maintenance notes

The consolidated RE_TEX2D regex uses non-greedy `*?` quantifiers and optional groups. Test carefully with real MilkDrop shader sources from `presets/milk/passed/`. The `is_uv_variable()` function is trivially verifiable — just confirm all 5 variable names are covered. If more GLSL-to-WGSL transpilation is added, prefer hand-written parsers over regexes for new patterns.