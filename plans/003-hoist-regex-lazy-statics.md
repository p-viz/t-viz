# Plan 003: Hoist shader transpilation regex compilation to LazyLock statics

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 8b4f442..HEAD -- src/shaders/transpile.rs`
> If any in-scope file changed, compare excerpts before proceeding.

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `8b4f442`, 2026-06-13

## Why this matters

`postprocess_wgsl` in `src/shaders/transpile.rs` compiles 70 `Regex::new()` calls inside a `for n in 0..10` loop (7 patterns × 10 channels). These are not `LazyLock` statics. Each `Regex::new()` involves parsing, NFA construction, and memory allocation. This causes perceptible jank (~tens of ms) on every preset switch or hot-reload.

## Current state

- `src/shaders/transpile.rs:719-801` — loop `for n in 0..10` compiles 7 regexes per iteration via `regex::Regex::new(&format!(...))`:
  - `re_sample` (line 720) — vec2<f32> sampler
  - `re_sample_vec3` (line 732) — vec3<f32> sampler
  - `re_sample_bias` (line 744) — vec2<f32> + bias sampler
  - `re_sample_bias_vec3` (line 756) — vec3<f32> + bias sampler
  - `re_lod` (line 768) — vec2<f32> + lod sampler
  - `re_lod_vec3` (line 778) — vec3<f32> + lod sampler
  - `re_fetch` (line 790) — texel fetch

Each pattern is parameterized only by the channel number `n` (0-9). The regex structure is identical for each `n`; only the literal `n` value changes.

## Commands you will need

| Purpose   | Command                        | Expected on success |
|-----------|--------------------------------|---------------------|
| Build     | `cargo build`                  | exit 0              |
| Tests     | `cargo test`                   | 187+ pass           |
| Lint      | `cargo clippy --all-targets`   | exit 0, no warnings |

## Scope

**In scope**:
- `src/shaders/transpile.rs`

**Out of scope**:
- `src/shaders/shadertoy.rs` (separate regex patterns, different context)
- `src/shaders/milkdrop.rs` (separate regex patterns)

## Git workflow

- Branch: `advisor/003-lazy-regex-statics`
- Single commit: `perf(shaders): hoist postprocess_wgsl regex compilations to LazyLock statics`

## Steps

### Step 1: Define LazyLock regex arrays

At the top of `src/shaders/transpile.rs` (after existing `use` statements and before `postprocess_wgsl`), add:

```rust
use std::sync::LazyLock;

struct ChannelRegexes {
    sample: regex::Regex,
    sample_vec3: regex::Regex,
    sample_bias: regex::Regex,
    sample_bias_vec3: regex::Regex,
    lod: regex::Regex,
    lod_vec3: regex::Regex,
    fetch: regex::Regex,
}

fn build_channel_regexes(n: usize) -> ChannelRegexes {
    ChannelRegexes {
        sample: regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        sample_vec3: regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec3<f32>\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        sample_bias: regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        sample_bias_vec3: regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec3<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        lod: regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_lod_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        lod_vec3: regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_lod_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec3<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        fetch: regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_texel_fetch_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<i32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*i32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
    }
}

static CHANNEL_REGEXES: LazyLock<[ChannelRegexes; 10]> = LazyLock::new(|| {
    [
        build_channel_regexes(0),
        build_channel_regexes(1),
        build_channel_regexes(2),
        build_channel_regexes(3),
        build_channel_regexes(4),
        build_channel_regexes(5),
        build_channel_regexes(6),
        build_channel_regexes(7),
        build_channel_regexes(8),
        build_channel_regexes(9),
    ]
});
```

### Step 2: Rewrite postprocess_wgsl to use statics

Replace the entire `for n in 0..10` loop in `postprocess_wgsl` (lines 719-801) with:

```rust
for n in 0..10 {
    let re = &CHANNEL_REGEXES[n];

    let replacement_sample = format!(
        "fn ichannel_sample_{}_($1: vec2<f32>) -> vec4<f32> {{\n    return textureSample(iChannel{}, iChannelSampler{}, $1);\n}}",
        n, n, n
    );
    result = re.sample.replace_all(&result, &replacement_sample).to_string();

    let replacement_sample_vec3 = format!(
        "fn ichannel_sample_{}_($1: vec3<f32>) -> vec4<f32> {{\n    return textureSample(iChannel{}, iChannelSampler{}, $1.xy);\n}}",
        n, n, n
    );
    result = re.sample_vec3.replace_all(&result, &replacement_sample_vec3).to_string();

    let replacement_sample_bias = format!(
        "fn ichannel_sample_{}_($1: vec2<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleBias(iChannel{}, iChannelSampler{}, $1, $2);\n}}",
        n, n, n
    );
    result = re.sample_bias.replace_all(&result, &replacement_sample_bias).to_string();

    let replacement_sample_bias_vec3 = format!(
        "fn ichannel_sample_{}_($1: vec3<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleBias(iChannel{}, iChannelSampler{}, $1.xy, $2);\n}}",
        n, n, n
    );
    result = re.sample_bias_vec3.replace_all(&result, &replacement_sample_bias_vec3).to_string();

    let replacement_lod = format!(
        "fn ichannel_sample_lod_{}_($1: vec2<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleLevel(iChannel{}, iChannelSampler{}, $1, $2);\n}}",
        n, n, n
    );
    result = re.lod.replace_all(&result, &replacement_lod).to_string();

    let replacement_lod_vec3 = format!(
        "fn ichannel_sample_lod_{}_($1: vec3<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleLevel(iChannel{}, iChannelSampler{}, $1.xy, $2);\n}}",
        n, n, n
    );
    result = re.lod_vec3.replace_all(&result, &replacement_lod_vec3).to_string();

    let replacement_fetch = format!(
        "fn ichannel_texel_fetch_{}_($1: vec2<i32>, $2: i32) -> vec4<f32> {{\n    return textureLoad(iChannel{}, $1, $2);\n}}",
        n, n
    );
    result = re.fetch.replace_all(&result, &replacement_fetch).to_string();
}
```

**Verify**: `cargo test` → all pass; `cargo clippy --all-targets` → exit 0

### Step 3: Verify no behavioral change

Run the full test suite and verify shader transpilation tests still pass:
```
cargo test
```
Expected: 187+ tests pass.

## Test plan

- No new tests needed — the refactoring preserves identical regex behavior
- Existing shader transpilation tests validate correctness

## Done criteria

- [ ] `regex::Regex::new` does not appear inside `postprocess_wgsl` function body
- [ ] `CHANNEL_REGEXES` static exists with 10 entries
- [ ] `cargo test` exits 0
- [ ] `cargo clippy --all-targets` exits 0

## STOP conditions

- The code doesn't match the excerpts
- A step's verification fails twice
