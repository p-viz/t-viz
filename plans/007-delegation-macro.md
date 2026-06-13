# Plan 007: Add delegation macro for DynamicEffect VisualEffect impl

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 8b4f442..HEAD -- src/vis/dynamic_effect.rs`
> If any in-scope file changed, compare excerpts before proceeding.

## Status

- **Priority**: P3
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: tech-debt
- **Planned at**: commit `8b4f442`, 2026-06-13

## Why this matters

`impl VisualEffect for DynamicEffect` at `src/vis/dynamic_effect.rs:803-971` is ~170 lines of mechanical delegation: every trait method matches on all 4 variants (`Wgsl`, `ShaderToy`, `Isf`, `MilkDrop`) and calls the same method on the inner type. Adding a 5th variant requires modifying every method. A macro can reduce this to ~15 lines.

## Current state

- `src/vis/dynamic_effect.rs:803-971` — `impl VisualEffect for DynamicEffect` with 11 methods, each doing `match self { ... }` delegating identically to all 4 variants
- `src/vis/dynamic_effect.rs:758-762` — the enum definition:
  ```rust
  pub enum DynamicEffect {
      Wgsl(WgslEffect),
      ShaderToy(ShaderToyEffect),
      Isf(IsfEffect),
      MilkDrop(MilkDropEffect),
  }
  ```

## Commands you will need

| Purpose   | Command                        | Expected on success |
|-----------|--------------------------------|---------------------|
| Build     | `cargo build`                  | exit 0              |
| Tests     | `cargo test`                   | 187+ pass           |
| Lint      | `cargo clippy --all-targets`   | exit 0, no warnings |

## Scope

**In scope**:
- `src/vis/dynamic_effect.rs`

**Out of scope**:
- Any changes to the `VisualEffect` trait
- Any changes to the 4 inner effect types

## Steps

### Step 1: Add delegation macro

At the top of `src/vis/dynamic_effect.rs` (after imports), add:

```rust
macro_rules! delegate_visual_effect {
    ($self:ident, $method:ident $(, $arg:ident : $arg_ty:ty )*) => {
        match $self {
            DynamicEffect::Wgsl(e) => e.$method($($arg),*),
            DynamicEffect::ShaderToy(e) => e.$method($($arg),*),
            DynamicEffect::Isf(e) => e.$method($($arg),*),
            DynamicEffect::MilkDrop(e) => e.$method($($arg),*),
        }
    };
}
```

### Step 2: Rewrite impl VisualEffect using the macro

Replace the entire `impl VisualEffect for DynamicEffect` block (lines 803-971) with:

```rust
impl VisualEffect for DynamicEffect {
    fn name(&self) -> &str {
        delegate_visual_effect!(self, name)
    }

    fn init(&mut self, device: &wgpu::Device, config: &RenderConfig) {
        delegate_visual_effect!(self, init, device, config)
    }

    fn update(
        &mut self,
        queue: &wgpu::Queue,
        features: &AudioFeatures,
        time: f32,
        dt: f32,
        resolution: (u32, u32),
    ) {
        delegate_visual_effect!(self, update, queue, features, time, dt, resolution)
    }

    fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        intermediate_view: Option<&wgpu::TextureView>,
        feedback_view: Option<&wgpu::TextureView>,
    ) {
        delegate_visual_effect!(self, render, encoder, target_view, intermediate_view, feedback_view)
    }

    fn bind_audio_texture(
        &mut self,
        device: &wgpu::Device,
        audio_view: &wgpu::TextureView,
        audio_view_isf_fft: &wgpu::TextureView,
        audio_view_isf_wave: &wgpu::TextureView,
    ) {
        delegate_visual_effect!(self, bind_audio_texture, device, audio_view, audio_view_isf_fft, audio_view_isf_wave)
    }

    fn bind_feedback_texture(&mut self, _device: &wgpu::Device, _view: &wgpu::TextureView) {}

    fn bind_textures(
        &mut self,
        device: &wgpu::Device,
        audio_view: &wgpu::TextureView,
        audio_view_isf_fft: &wgpu::TextureView,
        audio_view_isf_wave: &wgpu::TextureView,
        feedback_view: &wgpu::TextureView,
        intermediate_view: &wgpu::TextureView,
    ) {
        delegate_visual_effect!(self, bind_textures, device, audio_view, audio_view_isf_fft, audio_view_isf_wave, feedback_view, intermediate_view)
    }

    fn is_multi_pass(&self) -> bool {
        delegate_visual_effect!(self, is_multi_pass)
    }

    fn is_milkdrop(&self) -> bool {
        match self {
            DynamicEffect::MilkDrop(_) => true,
            _ => false,
        }
    }

    fn get_fft_attack_decay(&self) -> (f32, f32) {
        delegate_visual_effect!(self, get_fft_attack_decay)
    }

    fn render_graph(&self) -> Option<&RenderGraph> {
        delegate_visual_effect!(self, render_graph)
    }

    fn render_blurs(&self, encoder: &mut wgpu::CommandEncoder, device: &wgpu::Device) {
        if let DynamicEffect::MilkDrop(e) = self {
            e.render_blurs(encoder, device);
        }
    }
}
```

Note: `is_milkdrop` and `render_blurs` are NOT delegated via the macro because they have variant-specific logic (not all variants behave identically). Keep them as explicit match arms.

### Step 3: Verify

```
cargo test && cargo clippy --all-targets
```

## Test plan

- No new tests needed — behavioral equivalence preserved by construction

## Done criteria

- [ ] `delegate_visual_effect!` macro exists in `dynamic_effect.rs`
- [ ] `impl VisualEffect for DynamicEffect` uses the macro for delegation
- [ ] `is_milkdrop` and `render_blurs` remain as explicit match arms
- [ ] `cargo test` exits 0
- [ ] `cargo clippy --all-targets` exits 0

## STOP conditions

- The code doesn't match the excerpts
- A step's verification fails twice
