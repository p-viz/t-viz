# Plan 004: Code hygiene — eprintln→tracing, deduplicate upsert, replace wildcard re-exports, extract binding constants

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 8b4f442..HEAD -- src/shaders/transpile.rs src/shaders/custom_waves.rs src/shaders/custom_shapes.rs src/shaders/mod.rs src/vis/mod.rs src/renderer/bindings.rs`
> If any in-scope file changed, compare excerpts before proceeding.

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: tech-debt
- **Planned at**: commit `8b4f442`, 2026-06-13

## Why this matters

Four independent code-hygiene issues:
1. 18 `eprintln!` calls bypass the structured tracing pipeline — error output is unformatted and unfilterable
2. Identical `upsert()` helper duplicated in two files — bug fix must be applied twice
3. Wildcard `pub use *` exports in `src/shaders/mod.rs` and `src/vis/mod.rs` pollute the public module surface
4. Magic binding numbers (0,1,2,3,4,5,24,25) scattered as raw literals across 5+ files

## Current state

### eprintln (18 sites)
- `src/shaders/shadertoy.rs:432,434,436,827`
- `src/shaders/milkdrop.rs:981,983,985,1789`
- `src/shaders/isf.rs:456,458,460,789`
- `src/shaders/math_engine.rs:1198`
- `src/shaders/math_context.rs:581,586,588`
- `src/audio/scan.rs:20,100`

### Duplicate upsert
- `src/shaders/custom_waves.rs:12-17` — identical `fn upsert(map, key, val)`
- `src/shaders/custom_shapes.rs:11-17` — identical copy

### Wildcard re-exports
- `src/shaders/mod.rs:21` — `pub use math_context::*;`
- `src/shaders/mod.rs:23` — `pub use milkdrop_rewriter::*;`
- `src/shaders/mod.rs:25` — `pub use vertex_types::*;`
- `src/shaders/mod.rs:31` — `pub use loader::*;`
- `src/vis/mod.rs` — `pub use bind_group::*;` and `pub use isf_uniform::*;`

### Magic binding numbers
- `src/shaders/transpile.rs:51-73` (WGSL_ICANAL_PREAMBLE)
- `src/vis/dynamic_effect.rs:124-213` (create_base_layout_entries)
- `src/vis/bind_group.rs:27-80`
- `src/shaders/milkdrop.rs:351-586` (preamble)

## Commands you will need

| Purpose   | Command                        | Expected on success |
|-----------|--------------------------------|---------------------|
| Build     | `cargo build`                  | exit 0              |
| Tests     | `cargo test`                   | 187+ pass           |
| Lint      | `cargo clippy --all-targets`   | exit 0, no warnings |

## Scope

**In scope**:
- `src/shaders/shadertoy.rs`, `src/shaders/milkdrop.rs`, `src/shaders/isf.rs`, `src/shaders/math_engine.rs`, `src/shaders/math_context.rs`, `src/audio/scan.rs`
- `src/shaders/custom_waves.rs`, `src/shaders/custom_shapes.rs`
- `src/shaders/mod.rs`, `src/vis/mod.rs`
- `src/renderer/bindings.rs` (new file)
- `src/shaders/transpile.rs`, `src/vis/dynamic_effect.rs`, `src/vis/bind_group.rs`, `src/shaders/milkdrop.rs` (binding constants)

**Out of scope**:
- Any behavioral changes
- Any changes to GPU pipeline logic

## Steps

### Step 1: Replace eprintln! with tracing

For each `eprintln!` call:
- If it's a user-facing error message (e.g., `"Error reading directory"`, `"Preset FAIL"`), replace with `tracing::error!()`
- If it's a debug dump (e.g., `"--- PREPROCESSED GLSL ---"`), replace with `tracing::trace!()` for the header/footer and `tracing::trace!()` for each line
- If it's in `math_context.rs` (debug STMT/OP output), replace with `tracing::debug!()` or `tracing::trace!()`

Example transformation:
```rust
// Before
eprintln!("--- PREPROCESSED GLSL ---");
for (i, line) in preprocessed.lines().enumerate() {
    eprintln!("{:4}: {}", i + 1, line);
}
eprintln!("-------------------------");

// After
tracing::trace!("--- PREPROCESSED GLSL ---");
for (i, line) in preprocessed.lines().enumerate() {
    tracing::trace!("{:4}: {}", i + 1, line);
}
tracing::trace!("-------------------------");
```

**Verify**: `cargo build` → exit 0

### Step 2: Extract duplicate upsert to shared module

Create a new function in `src/shaders/math_context.rs` (it already imports `HashMap` and `Value`):

```rust
pub(crate) fn upsert(map: &mut HashMap<String, Value>, key: &str, val: Value) {
    if let Some(existing) = map.get_mut(key) {
        *existing = val;
    } else {
        map.insert(key.to_string(), val);
    }
}
```

Then in `src/shaders/custom_waves.rs` and `src/shaders/custom_shapes.rs`, remove the local `fn upsert(...)` and add:
```rust
use crate::shaders::math_context::upsert;
```

**Verify**: `cargo test` → all pass

### Step 3: Replace wildcard re-exports with named exports

In `src/shaders/mod.rs`, replace:
```rust
pub use math_context::*;
pub use milkdrop_rewriter::*;
pub use vertex_types::*;
pub use loader::*;
```

First, determine which items from each module are actually used outside `src/shaders/` by searching for imports. Then replace with explicit named re-exports. For example:
```rust
pub use math_context::{upsert, HashMapContext, VertexContext};
pub use milkdrop_rewriter::{rewrite_buffer_expressions};
pub use vertex_types::{Node, DrawCall};
pub use loader::{load_shader_as_effect, read_shader_source};
```

Do the same for `src/vis/mod.rs` if wildcard re-exports exist there.

**Verify**: `cargo test` → all pass; `cargo clippy --all-targets` → exit 0

### Step 4: Extract shared binding constants

Create `src/renderer/bindings.rs`:
```rust
pub const BINDING_UNIFORM: u32 = 0;
pub const BINDING_AUDIO_TEXTURE: u32 = 1;
pub const BINDING_SAMPLER: u32 = 2;
pub const BINDING_FEEDBACK: u32 = 3;
pub const BINDING_INTERMEDIATE: u32 = 4;
pub const BINDING_ISF_FFT: u32 = 5;
pub const BINDING_ISF_WAVE: u32 = 6;
pub const BINDING_SAMPLER_24: u32 = 24;
pub const BINDING_SAMPLER_25: u32 = 25;
```

(Adjust the exact names and values by reading the actual binding usage in `transpile.rs:51-73`, `dynamic_effect.rs:124-213`, `bind_group.rs:27-80`, and `milkdrop.rs:351-586`.)

Add `pub mod bindings;` to `src/renderer/mod.rs`.

Then replace raw numeric literals in the binding-related code with these constants.

**Verify**: `cargo test` → all pass; `cargo clippy --all-targets` → exit 0

### Step 5: Full verification

```
cargo test && cargo clippy --all-targets
```
Expected: all tests pass, no clippy warnings.

## Test plan

- No new tests needed — all changes are mechanical refactorings
- Existing tests validate correctness

## Done criteria

- [ ] No `eprintln!` calls remain in production code (`grep -rn 'eprintln!' src/ --include='*.rs'` should only find test code)
- [ ] `upsert` function exists in one place only
- [ ] No `pub use *` wildcard re-exports in `src/shaders/mod.rs` or `src/vis/mod.rs`
- [ ] `src/renderer/bindings.rs` exists with shared constants
- [ ] `cargo test` exits 0
- [ ] `cargo clippy --all-targets` exits 0

## STOP conditions

- The code doesn't match the excerpts
- A step's verification fails twice
- The wildcard re-export replacement requires understanding which items are actually used externally (if uncertain, grep for each item's import sites first)
