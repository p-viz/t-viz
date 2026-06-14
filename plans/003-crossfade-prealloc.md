# Plan 003: Pre-allocate crossfade GPU resources and cache pipeline

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/renderer/gpu.rs src/renderer/pipeline.rs`

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: MED
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-06-14

## Why this matters

Every preset switch allocates 2 full-resolution GPU textures, compiles the crossfade WGSL shader, creates a render pipeline, and builds a bind group — all synchronously on the main thread during `handle_preset_switch()`. This adds 5-50ms of stutter on the exact frame the user presses a key. The crossfade shader (`crossfade.wgsl`) is constant and never changes, so the pipeline compilation is fully redundant across switches. The textures can be pre-allocated once and reused.

## Current state

- `src/renderer/gpu.rs:38-66` — `CrossfadeState::new()` allocates 2 textures via `device.create_texture()`
- `src/renderer/gpu.rs:68-69` — calls `pipeline::create_crossfade_pipeline()` which compiles WGSL modules and creates a render pipeline
- `src/renderer/gpu.rs:74-106` — creates uniform buffer and bind group
- `src/renderer/pipeline.rs:47-136` — `create_crossfade_pipeline()` creates bind group layout, shader modules, pipeline layout, and render pipeline
- `src/renderer/gpu.rs:880-888` — `handle_preset_switch()` calls `CrossfadeState::new()`
- `src/renderer/gpu.rs:15-27` — `CrossfadeState` struct definition

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/renderer/gpu.rs` — pre-allocate crossfade textures, cache pipeline and layout
- `src/renderer/pipeline.rs` — no changes needed (function is already pure)

**Out of scope**:
- Changes to the crossfade rendering logic itself
- Changes to the `CrossfadeState` rendering code

## Steps

### Step 1: Add crossfade resources to GpuRenderer

Add fields to `GpuRenderer` (in `gpu.rs`) to store pre-allocated crossfade resources:

```rust
// Pre-allocated crossfade resources (initialized once)
crossfade_pipeline: Option<wgpu::RenderPipeline>,
crossfade_bind_group_layout: Option<wgpu::BindGroupLayout>,
crossfade_old_texture: Option<wgpu::Texture>,
crossfade_new_texture: Option<wgpu::Texture>,
```

**Verify**: `cargo check` → exit 0

### Step 2: Initialize crossfade resources in GpuRenderer::new()

After the renderer is created, pre-allocate the crossfade textures and compile the pipeline:

```rust
let (crossfade_pipeline, crossfade_bgl) = pipeline::create_crossfade_pipeline(&device, config.texture_format);
let crossfade_old_texture = device.create_texture(/* same descriptor as CrossfadeState::new */);
let crossfade_new_texture = device.create_texture(/* same descriptor */);
```

Store these in the `GpuRenderer` fields. The textures should use the same format and dimensions as the render target.

**Verify**: `cargo check` → exit 0

### Step 3: Modify CrossfadeState::new() to accept pre-allocated resources

Change `CrossfadeState::new()` to accept references to the pre-allocated textures and pipeline instead of creating them:

```rust
pub fn new(
    device: &wgpu::Device,
    config: &RenderConfig,
    sampler: &wgpu::Sampler,
    old_texture: &wgpu::Texture,
    new_texture: &wgpu::Texture,
    pipeline: &wgpu::RenderPipeline,
    bind_group_layout: &wgpu::BindGroupLayout,
    old_effect_index: usize,
    new_effect_index: usize,
    duration: f32,
) -> Self
```

Inside, only create the texture views, uniform buffer, and bind group (no texture or pipeline creation).

**Verify**: `cargo check` → exit 0

### Step 4: Update handle_preset_switch() to use pre-allocated resources

In `handle_preset_switch()`, pass the pre-allocated resources from `GpuRenderer` to `CrossfadeState::new()`.

**Verify**: `cargo check` → exit 0
**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all existing tests pass
- Manual: switch presets rapidly — stutters should be reduced

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -n "create_crossfade_pipeline\|create_texture.*Crossfade" src/renderer/gpu.rs` — no occurrences inside `CrossfadeState::new()` or `handle_preset_switch()`
- [ ] `plans/README.md` status row updated

## STOP conditions

- The pre-allocated textures are the wrong size/format for the render target — STOP and report.
- `CrossfadeState` needs to own the textures (e.g., for resize) — STOP and report.

## Maintenance notes

- If render target resize is added in the future, the pre-allocated textures must be recreated at the new size.
- The pipeline only depends on texture format, which doesn't change at runtime.
