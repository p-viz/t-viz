# Plan 018: Reuse transition textures to avoid per-transition GPU alloc/free

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/renderer/gpu.rs src/renderer/mod.rs`
> If either file changed, verify `TransitionState::new()` at `gpu.rs:34` and its
> texture creation at lines 46–74 match the excerpt; on a mismatch, treat it as
> a STOP condition.

## Status

- **Priority**: P3
- **Effort**: M
- **Risk**: MED
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

Every preset switch creates two new `wgpu::Texture` objects at full render resolution in `TransitionState::new()` (`gpu.rs:46-74`). At `--scale 4` with a 1920×1080 terminal region, each texture is 7680×4320 = ~133MB, totaling ~266MB allocated and freed per transition. For rapid manual preset cycling (e.g., pressing next/previous quickly), this causes repeated driver-level allocation/deallocation cycles.

## Current state

`src/renderer/gpu.rs`, `TransitionState::new()` lines 34–74:
```rust
pub fn new(
    device: &wgpu::Device, config: &RenderConfig, sampler: &wgpu::Sampler,
    transition_pipeline: &wgpu::RenderPipeline,
    transition_bind_group_layout: &wgpu::BindGroupLayout,
    old_effect_index: usize, new_effect_index: usize,
    duration: f32, transition_mode: u32,
) -> Self {
    let old_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Transition Old Texture"),
        // ... full resolution texture ...
    });
    let new_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Transition New Texture"),
        // ... full resolution texture ...
    });
    // ... views, bind groups ...
}
```

Textures are destroyed when `TransitionState` is dropped at the end of a transition.

The `TransitionState` is stored in `GpuRenderer` as `pub transition: Option<TransitionState>` (somewhere in `gpu.rs`).

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all pass            |

## Scope

**In scope**:
- `src/renderer/gpu.rs` — add reusable transition textures to `GpuRenderer`, modify `TransitionState::new()` to accept existing textures or create them from a pool
- `src/renderer/mod.rs` — may need to update type exports if structs change

**Out of scope**:
- Changing the transition rendering logic (composite shader, timing, etc.)
- Adding a general-purpose GPU texture pool
- Changing `TransitionState` fields other than texture creation

## Git workflow

- Branch: `advisor/018-reuse-transition-textures`
- Commit message style: `perf: reuse transition textures to avoid per-transition GPU alloc/free`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Add reusable textures to `GpuRenderer`

Add two fields to the `GpuRenderer` struct:
```rust
transition_old_texture: Option<wgpu::Texture>,
transition_new_texture: Option<wgpu::Texture>,
```

Initialize them as `None` in the constructor (where other fields are initialized).

**Verify**: `grep "transition_old_texture\|transition_new_texture" src/renderer/gpu.rs` shows the new fields.

### Step 2: Lazy-create the textures on first transition

In the method that starts a transition (find where `TransitionState::new()` is called), add logic to create the textures lazily on first use and reuse them on subsequent transitions:

```rust
// Before calling TransitionState::new():
if self.transition_old_texture.is_none() {
    self.transition_old_texture = Some(device.create_texture(/* old texture descriptor */));
    self.transition_new_texture = Some(device.create_texture(/* new texture descriptor */));
}
```

Then pass `self.transition_old_texture.as_ref().unwrap()` and `self.transition_new_texture.as_ref().unwrap()` to `TransitionState::new()`.

**Verify**: Textures are no longer created inside `TransitionState::new()` — they're created once in `GpuRenderer` and reused.

### Step 3: Update `TransitionState::new()` signature

Change `TransitionState::new()` to accept pre-created textures (and views, or create views internally):

```rust
pub fn new(
    device: &wgpu::Device,
    old_texture: &wgpu::Texture,
    new_texture: &wgpu::Texture,
    // ... rest of params ...
) -> Self {
    let old_view = old_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let new_view = new_texture.create_view(&wgpu::TextureViewDescriptor::default());
    // ... rest unchanged ...
}
```

Remove the `device.create_texture()` calls from inside `new()`.

**Verify**: `grep "create_texture" src/renderer/gpu.rs` shows the transition texture creation only in the lazy-init path of `GpuRenderer`, not in `TransitionState::new()`.

### Step 4: Handle resize

If the render resolution changes (terminal resize), the transition textures must be recreated. Find where `GpuRenderer::resize()` is called and add recreation logic:

```rust
// In resize() or the method that handles resolution changes:
self.transition_old_texture = None;
self.transition_new_texture = None;
```

This forces lazy recreation on the next transition at the new resolution.

**Verify**: The resize path sets transition textures to `None`.

### Step 5: Build and test

```
cargo check
cargo test
```
→ Both exit 0.

## Test plan

```
cargo test
```
→ All pass. The GPU tests (`test_gpu_renderer_async_readback`) don't test transitions directly — transitions are tested manually. Run the application and test:
1. Start with an audio file
2. Cycle through presets (right-brace key) — transitions should appear and animate correctly
3. Resize the terminal — transitions should continue to work at the new size

## Done criteria

- [ ] `TransitionState::new()` accepts pre-created textures instead of creating new ones
- [ ] `GpuRenderer` holds `transition_old_texture` and `transition_new_texture` as lazily-initialized `Option<wgpu::Texture>`
- [ ] Resizing the terminal recreates the transition textures
- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] No files outside `src/renderer/gpu.rs` and `src/renderer/mod.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The `TransitionState` struct has been significantly refactored since this plan was written
- The method that starts a transition is not clearly identifiable (search for `transition = Some(TransitionState::new(`)
- `cargo test` fails — GPU resource management changes can break existing tests

## Maintenance notes

The lazy-init pattern means the first transition after startup will allocate textures (same as before). Each subsequent transition reuses them. If the render resolution changes between transitions, the old textures are dropped and re-created lazily. A general-purpose texture pool is overkill for two textures; this targeted approach is sufficient. Reviewer should pay attention to the resize path — if the old textures are not dropped before recreation, the GPU device will run out of memory after many resize cycles.