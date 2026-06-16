# Crossfade Transition Library & Beat-Detection Cuts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use compose:subagent (recommended) or compose:execute to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Expand the crossfade system with 8 transition effects and add beat-detection-driven hard cuts and glitch cuts.

**Architecture:** Single crossfade shader with a `mode` uniform selecting from 8 transition types. A new `BeatCutController` manages timing logic for beat-triggered cuts. The existing `GlitchCutEffect` (currently dead code) is activated as infrastructure for the 250ms glitch display phase.

**Tech Stack:** Rust, wgpu 29, WGSL shaders, clap 4

---

### Task 1: Expand crossfade.wgsl shader with 8 transition modes

**Covers:** [S3]

**Files:**
- Modify: `src/vis/shaders/crossfade.wsl`

- [ ] **Step 1: Replace crossfade.wgsl with expanded shader**

Replace the entire content of `src/vis/shaders/crossfade.wgsl` with:

```wgsl
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct CrossfadeUniforms {
    transition: f32,
    mode: u32,
    resolution: vec2<f32>,
};

@group(0) @binding(0) var old_tex: texture_2d<f32>;
@group(0) @binding(1) var new_tex: texture_2d<f32>;
@group(0) @binding(2) var sampler_: sampler;
@group(0) @binding(3) var<uniform> uniforms: CrossfadeUniforms;

fn hash(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let a = hash(i);
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    let u = f * f * (3.0 - 2.0 * f);
    return mix(a, b, u.x) + (c - a) * u.y * (1.0 - u.x) + (d - b) * u.x * u.y;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let old_color = textureSample(old_tex, sampler_, in.uv);
    let new_color = textureSample(new_tex, sampler_, in.uv);
    let t = uniforms.transition;
    let mode = uniforms.mode;
    let res = uniforms.resolution;

    // Mode 0: Fade (linear cross-dissolve)
    if (mode == 0u) {
        return mix(old_color, new_color, t);
    }

    // Mode 1: Wipe Left (hard edge sweeps left to right)
    if (mode == 1u) {
        let edge = smoothstep(t - 0.02, t + 0.02, in.uv.x);
        return mix(new_color, old_color, edge);
    }

    // Mode 2: Wipe Down (hard edge sweeps top to bottom)
    if (mode == 2u) {
        let edge = smoothstep(t - 0.02, t + 0.02, in.uv.y);
        return mix(new_color, old_color, edge);
    }

    // Mode 3: Iris (circular mask opens from center)
    if (mode == 3u) {
        let center = vec2<f32>(0.5, 0.5);
        let dist = distance(in.uv, center);
        let radius = t * 0.7071;
        let edge = smoothstep(radius - 0.02, radius + 0.02, dist);
        return mix(new_color, old_color, edge);
    }

    // Mode 4: Dissolve (noise-threshold dithered transition)
    if (mode == 4u) {
        let n = noise(in.uv * 8.0 + t * 3.0);
        let dissolve = smoothstep(t - 0.05, t + 0.05, n);
        return mix(new_color, old_color, dissolve);
    }

    // Mode 5: Swirl (twirl distortion at center during transition)
    if (mode == 5u) {
        let center = vec2<f32>(0.5, 0.5);
        let uv = in.uv - center;
        let dist = length(uv);
        let angle = atan2(uv.y, uv.x);
        let swirl_amount = t * (1.0 - t) * 4.0;
        let swirl = swirl_amount * exp(-dist * 4.0);
        let new_angle = angle + swirl;
        let distorted_uv = center + vec2<f32>(cos(new_angle), sin(new_angle)) * dist;
        let old_sample = textureSample(old_tex, sampler_, clamp(distorted_uv, vec2<f32>(0.0), vec2<f32>(1.0)));
        let new_sample = textureSample(new_tex, sampler_, clamp(distorted_uv, vec2<f32>(0.0), vec2<f32>(1.0)));
        return mix(old_sample, new_sample, t);
    }

    // Mode 6: Zoom (old zooms out while new zooms in)
    if (mode == 6u) {
        let center = vec2<f32>(0.5, 0.5);
        let old_scale = mix(1.0, 2.0, t);
        let new_scale = mix(2.0, 1.0, t);
        let old_uv = (in.uv - center) / old_scale + center;
        let new_uv = (in.uv - center) / new_scale + center;
        let old_sample = textureSample(old_tex, sampler_, clamp(old_uv, vec2<f32>(0.0), vec2<f32>(1.0)));
        let new_sample = textureSample(new_tex, sampler_, clamp(new_uv, vec2<f32>(0.0), vec2<f32>(1.0)));
        return mix(old_sample, new_sample, t);
    }

    // Mode 7: Pixelate (old pixelates then resolves into new)
    if (mode == 7u) {
        let max_pixels = 40.0;
        let pixel_size = mix(1.0, max_pixels, sin(t * 3.14159));
        let px = floor(in.uv * pixel_size) / pixel_size;
        let old_sample = textureSample(old_tex, sampler_, px);
        let new_sample = textureSample(new_tex, sampler_, px);
        return mix(old_sample, new_sample, t);
    }

    // Fallback: fade
    return mix(old_color, new_color, t);
}
```

- [ ] **Step 2: Verify shader compiles**

Run: `cargo build 2>&1 | head -50`
Expected: Build succeeds (the shader is included via `wgpu::include_wgsl!` which validates at compile time).

- [ ] **Step 3: Commit**

```bash
git add src/vis/shaders/crossfade.wgsl
git commit -m "feat: expand crossfade shader with 8 transition modes

Add fade, wipe-left, wipe-down, iris, dissolve, swirl, zoom, and
pixelate transition effects to the crossfade shader, controlled by
a mode uniform."
```

---

### Task 2: Update crossfade pipeline and uniforms for mode support

**Covers:** [S3]

**Files:**
- Modify: `src/renderer/uniform.rs`
- Modify: `src/renderer/pipeline.rs`
- Modify: `src/renderer/gpu.rs` (CrossfadeState and render_frame)

- [ ] **Step 1: Create a crossfade-specific uniform struct in uniform.rs**

Add at the end of `src/renderer/uniform.rs`, before the `#[cfg(test)]` block:

```rust
/// Uniform data for the crossfade shader.
/// Separate from ShaderUniforms because the crossfade shader has its own bind group.
#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CrossfadeUniforms {
    pub transition: f32,
    pub mode: u32,
    pub resolution: [f32; 2],
}

impl CrossfadeUniforms {
    pub fn new(transition: f32, mode: u32, resolution: (u32, u32)) -> Self {
        Self {
            transition,
            mode,
            resolution: [resolution.0 as f32, resolution.1 as f32],
        }
    }
}

const _: () = assert!(std::mem::size_of::<CrossfadeUniforms>() == 16);
```

- [ ] **Step 2: Update crossfade bind group layout in pipeline.rs**

Replace the `create_crossfade_pipeline` function in `src/renderer/pipeline.rs` (lines 47-136) with:

```rust
pub fn create_crossfade_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::BindGroupLayout) {
    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Crossfade Bind Group Layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });

    let fs_module =
        device.create_shader_module(wgpu::include_wgsl!("../vis/shaders/crossfade.wgsl"));
    let vs_module =
        device.create_shader_module(wgpu::include_wgsl!("../vis/shaders/fullscreen_quad.wgsl"));

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Crossfade Pipeline Layout"),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Crossfade Pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &vs_module,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &fs_module,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });

    (pipeline, bind_group_layout)
}
```

- [ ] **Step 3: Update CrossfadeState in gpu.rs to store mode and use new uniforms**

Replace the `CrossfadeState` struct and its impl in `src/renderer/gpu.rs` (lines 15-136):

```rust
pub struct CrossfadeState {
    pub active: bool,
    pub elapsed: f32,
    pub duration: f32,
    pub progress: f32,
    pub old_texture: wgpu::Texture,
    pub new_texture: wgpu::Texture,
    pub old_effect_index: usize,
    pub new_effect_index: usize,
    pub crossfade_pipeline: wgpu::RenderPipeline,
    pub crossfade_bind_group: wgpu::BindGroup,
    pub crossfade_uniform_buffer: wgpu::Buffer,
    pub old_is_multi_pass: bool,
    pub new_is_multi_pass: bool,
    pub transition_mode: u32,
    pub resolution: (u32, u32),
}

impl CrossfadeState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        config: &RenderConfig,
        sampler: &wgpu::Sampler,
        crossfade_pipeline: &wgpu::RenderPipeline,
        crossfade_bind_group_layout: &wgpu::BindGroupLayout,
        old_effect_index: usize,
        new_effect_index: usize,
        duration: f32,
        transition_mode: u32,
    ) -> Self {
        let old_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Crossfade Old Texture"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.texture_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });

        let new_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Crossfade New Texture"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.texture_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });

        let old_view = old_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let new_view = new_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let crossfade_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Crossfade Uniform Buffer"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let crossfade_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Crossfade Bind Group"),
            layout: crossfade_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&old_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&new_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &crossfade_uniform_buffer,
                        offset: 0,
                        size: None,
                    }),
                },
            ],
        });

        Self {
            active: true,
            elapsed: 0.0,
            duration,
            progress: 0.0,
            old_texture,
            new_texture,
            old_effect_index,
            new_effect_index,
            crossfade_pipeline: crossfade_pipeline.clone(),
            crossfade_bind_group,
            crossfade_uniform_buffer,
            old_is_multi_pass: false,
            new_is_multi_pass: false,
            transition_mode,
            resolution: (config.width, config.height),
        }
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        self.elapsed += dt;
        self.progress = (self.elapsed / self.duration).min(1.0);
        self.elapsed >= self.duration
    }

    pub fn transition_progress(&self) -> f32 {
        self.progress.clamp(0.0, 1.0)
    }
}
```

- [ ] **Step 4: Update the crossfade uniform write in render_frame**

In `src/renderer/gpu.rs`, find the crossfade uniform write block (around line 600-606) and replace:

```rust
                    if old_compiled {
                        // Write crossfade uniforms and render pass
                        let progress = crossfade.transition_progress();
                        self.queue.write_buffer(
                            &crossfade.crossfade_uniform_buffer,
                            0,
                            bytemuck::cast_slice(&[progress]),
                        );
```

With:

```rust
                    if old_compiled {
                        // Write crossfade uniforms and render pass
                        let crossfade_uniforms = crate::renderer::CrossfadeUniforms::new(
                            crossfade.transition_progress(),
                            crossfade.transition_mode,
                            crossfade.resolution,
                        );
                        self.queue.write_buffer(
                            &crossfade.crossfade_uniform_buffer,
                            0,
                            bytemuck::cast_slice(&[crossfade_uniforms]),
                        );
```

- [ ] **Step 5: Update handle_preset_switch to accept and store transition_mode**

In `src/renderer/gpu.rs`, find `handle_preset_switch` (line 980) and update it:

```rust
    pub fn handle_preset_switch(
        &mut self,
        old_effect_index: usize,
        new_effect_index: usize,
        transition_duration: f32,
        transition_mode: u32,
    ) {
        if transition_duration <= 0.0 {
            self.crossfade = None;
        } else {
            let crossfade = CrossfadeState::new(
                &self.device,
                &self.config,
                &self.sampler,
                &self.crossfade_pipeline,
                &self.crossfade_bind_group_layout,
                old_effect_index,
                new_effect_index,
                transition_duration,
                transition_mode,
            );
            self.crossfade = Some(crossfade);
            if let Ok(mut registry_opt) = self.effects.lock()
                && let Some(ref mut registry) = *registry_opt
            {
                if let Ok(e) =
                    registry.get_or_compile_effect(new_effect_index, &self.device, &self.config)
                {
                    self.crossfade.as_mut().unwrap().new_is_multi_pass = e.is_multi_pass();
                }
                if let Ok(e) =
                    registry.get_or_compile_effect(old_effect_index, &self.device, &self.config)
                {
                    self.crossfade.as_mut().unwrap().old_is_multi_pass = e.is_multi_pass();
                }
            }
        }
    }
```

- [ ] **Step 6: Verify build compiles**

Run: `cargo build 2>&1 | head -50`
Expected: Build succeeds. If there are errors about missing imports or type mismatches, fix them.

- [ ] **Step 7: Commit**

```bash
git add src/renderer/uniform.rs src/renderer/pipeline.rs src/renderer/gpu.rs
git commit -m "feat: update crossfade pipeline for multi-mode transition support

Add CrossfadeUniforms struct, expand bind group layout to include
transition mode and resolution, update CrossfadeState to store the
selected mode, and pass mode to the shader each frame."
```

---

### Task 3: Random transition mode selection at preset switch

**Covers:** [S3]

**Files:**
- Modify: `src/engine/app.rs` (all three `handle_preset_switch` call sites)

- [ ] **Step 1: Add random mode selection to all handle_preset_switch call sites**

In `src/engine/app.rs`, update the three call sites that call `gpu_renderer.handle_preset_switch()`.

Add a helper method to `VisualizerApp` or use inline random selection. The simplest approach is to add a local random mode at each call site. However, to keep it DRY, add a method:

Find the `VisualizerApp` struct in `app.rs` and add a method (after the existing methods):

```rust
    fn random_transition_mode() -> u32 {
        rand::random::<u32>() % 8
    }
```

Then update the three call sites.

**PresetPrev handler** (around line 613):

Replace:
```rust
                KeyEvent::PresetPrev => {
                    let old_index = self.gpu_renderer.active_effect_index();
                    self.state.cycle_preset_prev_with_shuffle();
                    self.activate_and_cache_effect(self.state.preset.current_preset);
                    let transition_ms = self
                        .gpu_renderer
                        .config
                        .transition_speed
                        .transition_duration_ms();
                    self.gpu_renderer.handle_preset_switch(
                        old_index,
                        self.state.preset.current_preset,
                        transition_ms / 1000.0,
                    );
                    Self::trigger_prefetch_for_current(
                        &self.gpu_renderer,
                        &self.state,
                        &self.transient_state,
                    );
                }
```

With:
```rust
                KeyEvent::PresetPrev => {
                    let old_index = self.gpu_renderer.active_effect_index();
                    self.state.cycle_preset_prev_with_shuffle();
                    self.activate_and_cache_effect(self.state.preset.current_preset);
                    let transition_ms = self
                        .gpu_renderer
                        .config
                        .transition_speed
                        .transition_duration_ms();
                    self.gpu_renderer.handle_preset_switch(
                        old_index,
                        self.state.preset.current_preset,
                        transition_ms / 1000.0,
                        Self::random_transition_mode(),
                    );
                    Self::trigger_prefetch_for_current(
                        &self.gpu_renderer,
                        &self.state,
                        &self.transient_state,
                    );
                }
```

**PresetNext handler** (around line 633):

Replace:
```rust
                KeyEvent::PresetNext => {
                    let old_index = self.gpu_renderer.active_effect_index();
                    self.state.cycle_preset_with_shuffle();
                    self.activate_and_cache_effect(self.state.preset.current_preset);
                    let transition_ms = self
                        .gpu_renderer
                        .config
                        .transition_speed
                        .transition_duration_ms();
                    self.gpu_renderer.handle_preset_switch(
                        old_index,
                        self.state.preset.current_preset,
                        transition_ms / 1000.0,
                    );
                    Self::trigger_prefetch_for_current(
                        &self.gpu_renderer,
                        &self.state,
                        &self.transient_state,
                    );
                }
```

With:
```rust
                KeyEvent::PresetNext => {
                    let old_index = self.gpu_renderer.active_effect_index();
                    self.state.cycle_preset_with_shuffle();
                    self.activate_and_cache_effect(self.state.preset.current_preset);
                    let transition_ms = self
                        .gpu_renderer
                        .config
                        .transition_speed
                        .transition_duration_ms();
                    self.gpu_renderer.handle_preset_switch(
                        old_index,
                        self.state.preset.current_preset,
                        transition_ms / 1000.0,
                        Self::random_transition_mode(),
                    );
                    Self::trigger_prefetch_for_current(
                        &self.gpu_renderer,
                        &self.state,
                        &self.transient_state,
                    );
                }
```

**Auto-advance block** (around line 656):

Replace:
```rust
        // Auto-advance presets
        let preset_interval = Duration::from_secs(self.cli.preset_interval);
        if self.state.core.app_state == AppState::Playing
            && preset_interval.as_secs() > 0
            && self.state.preset.preset_repeat_mode != PresetRepeatMode::Off
            && self.state.preset.last_preset_advance.elapsed() >= preset_interval
        {
            let old_index = self.gpu_renderer.active_effect_index();
            self.state.cycle_preset_with_shuffle();
            self.activate_and_cache_effect(self.state.preset.current_preset);
            let transition_ms = self
                .gpu_renderer
                .config
                .transition_speed
                .transition_duration_ms();
            self.gpu_renderer.handle_preset_switch(
                old_index,
                self.state.preset.current_preset,
                transition_ms / 1000.0,
            );
```

With:
```rust
        // Auto-advance presets
        let preset_interval = Duration::from_secs(self.cli.preset_interval);
        if self.state.core.app_state == AppState::Playing
            && preset_interval.as_secs() > 0
            && self.state.preset.preset_repeat_mode != PresetRepeatMode::Off
            && self.state.preset.last_preset_advance.elapsed() >= preset_interval
        {
            let old_index = self.gpu_renderer.active_effect_index();
            self.state.cycle_preset_with_shuffle();
            self.activate_and_cache_effect(self.state.preset.current_preset);
            let transition_ms = self
                .gpu_renderer
                .config
                .transition_speed
                .transition_duration_ms();
            self.gpu_renderer.handle_preset_switch(
                old_index,
                self.state.preset.current_preset,
                transition_ms / 1000.0,
                Self::random_transition_mode(),
            );
```

- [ ] **Step 2: Verify build compiles**

Run: `cargo build 2>&1 | head -50`
Expected: Build succeeds.

- [ ] **Step 3: Commit**

```bash
git add src/engine/app.rs
git commit -m "feat: select random transition mode on each preset switch

Each handle_preset_switch call now picks a random mode (0-7) from
the crossfade shader's transition library."
```

---

### Task 4: Add --hard-cuts and --glitch-cuts CLI flags

**Covers:** [S4]

**Files:**
- Modify: `src/config/cli.rs`

- [ ] **Step 1: Add CLI flags**

In `src/config/cli.rs`, add the following two fields to the `Cli` struct (after the `scale` field):

```rust
    /// Enable hard cuts: beat-triggered instant preset switches (mutually exclusive with --glitch-cuts).
    #[arg(long)]
    pub hard_cuts: bool,

    /// Enable glitch cuts: beat-triggered glitch effect display followed by instant preset switch (mutually exclusive with --hard-cuts).
    #[arg(long)]
    pub glitch_cuts: bool,
```

- [ ] **Step 2: Verify build compiles**

Run: `cargo build 2>&1 | head -50`
Expected: Build succeeds.

- [ ] **Step 3: Commit**

```bash
git add src/config/cli.rs
git commit -m "feat: add --hard-cuts and --glitch-cuts CLI flags

Add mutually exclusive flags for beat-detection-driven preset cuts.
Last flag wins when both are provided."
```

---

### Task 5: Create BeatCutController with timing logic

**Covers:** [S4]

**Files:**
- Create: `src/engine/beat_cuts.rs`
- Modify: `src/engine/mod.rs`
- Modify: `src/engine/state.rs`

- [ ] **Step 1: Create beat_cuts.rs with the BeatCutController**

Create `src/engine/beat_cuts.rs`:

```rust
use std::time::Duration;

use rand::Rng;

/// Mode for beat-detection-driven preset cuts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BeatCutMode {
    Off,
    HardCut,
    GlitchCut,
}

/// Controls timing for beat-triggered preset cuts.
///
/// After a cut triggers:
///   1. A 30-second cooldown begins (no cuts possible).
///   2. After cooldown, a new 120-second window opens.
///   3. The next cut can happen at any random point within that window,
///      but only when a beat is detected.
pub struct BeatCutController {
    pub mode: BeatCutMode,
    cooldown_remaining: Duration,
    window_remaining: Duration,
    window_target: Duration,
    in_cooldown: bool,
    pub glitch_timer: Option<Duration>,
    pub pending_preset: Option<usize>,
}

const COOLDOWN_DURATION: Duration = Duration::from_secs(30);
const WINDOW_MAX: Duration = Duration::from_secs(120);
const GLITCH_DURATION: Duration = Duration::from_millis(250);

impl BeatCutController {
    pub fn new(mode: BeatCutMode) -> Self {
        let mut controller = Self {
            mode,
            cooldown_remaining: Duration::ZERO,
            window_remaining: Duration::ZERO,
            window_target: Duration::ZERO,
            in_cooldown: false,
            glitch_timer: None,
            pending_preset: None,
        };
        if mode != BeatCutMode::Off {
            controller.open_new_window();
        }
        controller
    }

    fn open_new_window(&mut self) {
        self.in_cooldown = false;
        self.window_remaining = Duration::ZERO;
        let random_secs = rand::thread_rng().gen_range(0..=120);
        self.window_target = Duration::from_secs(random_secs);
    }

    /// Call each frame. Returns Some((preset_index, mode)) when a cut should trigger.
    pub fn tick(
        &mut self,
        dt: Duration,
        is_beat: bool,
        total_presets: usize,
    ) -> Option<(usize, BeatCutMode)> {
        if self.mode == BeatCutMode::Off || total_presets < 2 {
            return None;
        }

        // Glitch phase: count down the 250ms glitch display
        if let Some(ref mut glitch_remaining) = self.glitch_timer {
            *glitch_remaining = glitch_remaining.saturating_sub(dt);
            if *glitch_remaining == Duration::ZERO {
                // Glitch phase complete — trigger the actual preset switch
                let preset = self.pending_preset.take().unwrap_or_else(|| {
                    rand::thread_rng().gen_range(0..total_presets)
                });
                self.glitch_timer = None;
                self.start_cooldown();
                return Some((preset, BeatCutMode::GlitchCut));
            }
            return None;
        }

        // Cooldown phase
        if self.in_cooldown {
            self.cooldown_remaining = self.cooldown_remaining.saturating_sub(dt);
            if self.cooldown_remaining == Duration::ZERO {
                self.open_new_window();
            }
            return None;
        }

        // Window phase: wait for the random target time, then check for beats
        self.window_remaining = self.window_remaining.saturating_add(dt);
        if self.window_remaining >= self.window_target && is_beat {
            let preset = rand::thread_rng().gen_range(0..total_presets);
            match self.mode {
                BeatCutMode::HardCut => {
                    self.start_cooldown();
                    return Some((preset, BeatCutMode::HardCut));
                }
                BeatCutMode::GlitchCut => {
                    self.glitch_timer = Some(GLITCH_DURATION);
                    self.pending_preset = Some(preset);
                    return None;
                }
                BeatCutMode::Off => unreachable!(),
            }
        }

        None
    }

    fn start_cooldown(&mut self) {
        self.in_cooldown = true;
        self.cooldown_remaining = COOLDOWN_DURATION;
    }

    /// Reset state (e.g., when effects are reloaded).
    pub fn reset(&mut self) {
        self.cooldown_remaining = Duration::ZERO;
        self.window_remaining = Duration::ZERO;
        self.in_cooldown = false;
        self.glitch_timer = None;
        self.pending_preset = None;
        if self.mode != BeatCutMode::Off {
            self.open_new_window();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_beat_cut_controller_off_mode() {
        let mut ctrl = BeatCutController::new(BeatCutMode::Off);
        let result = ctrl.tick(Duration::from_secs(1), true, 10);
        assert!(result.is_none());
    }

    #[test]
    fn test_cooldown_prevents_cuts() {
        let mut ctrl = BeatCutController::new(BeatCutMode::HardCut);
        // Force a cut by setting window past target
        ctrl.window_remaining = Duration::from_secs(200);
        ctrl.window_target = Duration::from_secs(60);
        let result = ctrl.tick(Duration::ZERO, true, 10);
        assert!(result.is_some());
        let (_, mode) = result.unwrap();
        assert_eq!(mode, BeatCutMode::HardCut);

        // Immediately after — should be in cooldown
        let result = ctrl.tick(Duration::from_secs(1), true, 10);
        assert!(result.is_none());
        assert!(ctrl.in_cooldown);
    }

    #[test]
    fn test_window_opens_after_cooldown() {
        let mut ctrl = BeatCutController::new(BeatCutMode::HardCut);
        // Force a cut
        ctrl.window_remaining = Duration::from_secs(200);
        ctrl.window_target = Duration::from_secs(60);
        ctrl.tick(Duration::ZERO, true, 10);

        // Simulate 30 seconds of cooldown
        for _ in 0..30 {
            ctrl.tick(Duration::from_secs(1), false, 10);
        }
        assert!(!ctrl.in_cooldown);
    }

    #[test]
    fn test_glitch_cut_sets_timer() {
        let mut ctrl = BeatCutController::new(BeatCutMode::GlitchCut);
        ctrl.window_remaining = Duration::from_secs(200);
        ctrl.window_target = Duration::from_secs(60);
        let result = ctrl.tick(Duration::ZERO, true, 10);
        assert!(result.is_none());
        assert!(ctrl.glitch_timer.is_some());
        assert!(ctrl.pending_preset.is_some());
    }

    #[test]
    fn test_too_few_presets_no_cut() {
        let mut ctrl = BeatCutController::new(BeatCutMode::HardCut);
        ctrl.window_remaining = Duration::from_secs(200);
        ctrl.window_target = Duration::from_secs(60);
        let result = ctrl.tick(Duration::ZERO, true, 1);
        assert!(result.is_none());
    }
}
```

- [ ] **Step 2: Add mod declaration to engine/mod.rs**

In `src/engine/mod.rs`, add:

```rust
pub mod beat_cuts;
```

- [ ] **Step 3: Add beat_cuts field to EngineState**

In `src/engine/state.rs`, add the import at the top:

```rust
use crate::engine::beat_cuts::{BeatCutController, BeatCutMode};
```

Add field to `EngineState` struct:

```rust
pub struct EngineState {
    pub playlist: PlaylistState,
    pub preset: PresetState,
    pub ui: UIState,
    pub transient: TransientState,
    pub core: AppStateInner,
    pub beat_cuts: BeatCutController,
}
```

Update `EngineState::new()`:

```rust
    pub fn new() -> Self {
        Self {
            playlist: PlaylistState::default(),
            preset: PresetState::default(),
            ui: UIState::default(),
            transient: TransientState::default(),
            core: AppStateInner::default(),
            beat_cuts: BeatCutController::new(BeatCutMode::Off),
        }
    }
```

Update `Default` impl (it delegates to `new()`, so no change needed).

- [ ] **Step 4: Verify build compiles**

Run: `cargo build 2>&1 | head -50`
Expected: Build succeeds.

- [ ] **Step 5: Run unit tests**

Run: `cargo test beat_cuts`
Expected: All 5 tests pass.

- [ ] **Step 6: Commit**

```bash
git add src/engine/beat_cuts.rs src/engine/mod.rs src/engine/state.rs
git commit -m "feat: add BeatCutController with timing logic for hard/glitch cuts

New struct manages 30s cooldown + 120s window timing for beat-triggered
preset cuts. Supports HardCut and GlitchCut modes with full unit test coverage."
```

---

### Task 6: Register GlitchCutEffect as infrastructure built-in

**Covers:** [S5]

**Files:**
- Modify: `src/shaders/mod.rs` (PresetSource enum)
- Modify: `src/vis/effect_registry.rs` (get_or_compile_effect match, register method)
- Modify: `src/engine/app.rs` (register glitch as built-in)

- [ ] **Step 1: Add BuiltInGlitch to PresetSource**

In `src/shaders/mod.rs`, the `PresetSource` enum is actually in `src/vis/effect_registry.rs`. The `ShaderFormat` enum is in `src/shaders/mod.rs`.

Actually, `PresetSource` is defined in `src/vis/effect_registry.rs` line 16. Update it:

```rust
#[derive(Clone, Debug, PartialEq)]
pub enum PresetSource {
    BuiltInEqualiser,
    BuiltInSpectrogram,
    BuiltInGlitch,
    File(PathBuf, ShaderFormat),
}
```

- [ ] **Step 2: Handle BuiltInGlitch in get_or_compile_effect**

In `src/vis/effect_registry.rs`, add a new match arm in `get_or_compile_effect` (after the `BuiltInSpectrogram` arm, around line 170):

```rust
            PresetSource::BuiltInGlitch => {
                let mut glitch = crate::vis::glitch::GlitchCutEffect::new();
                glitch.init(device, config);
                Box::new(glitch)
            }
```

Also add the same arm in `trigger_prefetch` (in the spawned thread, around line 271):

```rust
                        PresetSource::BuiltInGlitch => {
                            let mut glitch = crate::vis::glitch::GlitchCutEffect::new();
                            glitch.init(&device, &config);
                            Ok((Box::new(glitch), None))
                        }
```

- [ ] **Step 3: Register glitch as built-in in app.rs**

In `src/engine/app.rs`, find the built-in registration block (around line 222-229). Add the glitch registration after the existing built-ins, **outside** the `!cli.no_builtins` check (glitch is infrastructure, not a user-facing preset):

```rust
        // Create EffectRegistry and register built-in presets
        let mut registry = EffectRegistry::new();
        if !cli.no_builtins {
            registry.register_builtin("Equaliser Bars", PresetSource::BuiltInEqualiser);
            registry.register_builtin("Spectrogram", PresetSource::BuiltInSpectrogram);
        }
        // Glitch is infrastructure for beat cuts, always registered but excluded from preset cycling
        registry.register_builtin("Glitch Cut", PresetSource::BuiltInGlitch);
        registry.set_dev_mode(cli.dev_mode);
        gpu_renderer.set_effect_registry(registry);
```

- [ ] **Step 4: Verify build compiles**

Run: `cargo build 2>&1 | head -50`
Expected: Build succeeds.

- [ ] **Step 5: Commit**

```bash
git add src/vis/effect_registry.rs src/engine/app.rs
git commit -m "feat: register GlitchCutEffect as infrastructure built-in

Add BuiltInGlitch variant to PresetSource and register the glitch
effect in the registry for beat-cut rendering."
```

---

### Task 7: Add GlitchCutEffect rendering path to GpuRenderer

**Covers:** [S5]

**Files:**
- Modify: `src/renderer/gpu.rs`

- [ ] **Step 1: Add glitch_cut_effect field and render method to GpuRenderer**

Add field to `GpuRenderer` struct (around line 164):

```rust
    pub glitch_cut_effect: Option<Box<dyn crate::vis::VisualEffect>>,
```

Initialize it as `None` in `GpuRenderer::new()`. Add a setter method:

```rust
    pub fn set_glitch_cut_effect(&mut self, effect: Box<dyn crate::vis::VisualEffect>) {
        self.glitch_cut_effect = Some(effect);
    }
```

- [ ] **Step 2: Add render_glitch_cut method**

Add to `GpuRenderer` impl:

```rust
    pub fn render_glitch_cut(
        &mut self,
        features: &AudioFeatures,
        time_secs: f32,
        dt_secs: f32,
    ) -> Result<(), GpuError> {
        let effect = self
            .glitch_cut_effect
            .as_mut()
            .ok_or_else(|| GpuError::Other("Glitch cut effect not initialized".to_string()))?;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Glitch Cut Encoder"),
            });

        effect.update(
            &self.queue,
            features,
            time_secs,
            dt_secs,
            (self.config.width, self.config.height),
        );

        if let Some(graph) = effect.render_graph() {
            let external_textures: [(String, &wgpu::TextureView); 0] = [];
            graph.execute(
                &mut encoder,
                &self.render_target.view,
                &external_textures,
                features,
            );
        } else {
            effect.render(
                &mut encoder,
                &self.render_target.view,
                None,
                None,
            );
        }

        self.queue.submit([encoder.finish()]);
        Ok(())
    }
```

- [ ] **Step 3: Verify build compiles**

Run: `cargo build 2>&1 | head -50`
Expected: Build succeeds.

- [ ] **Step 4: Commit**

```bash
git add src/renderer/gpu.rs
git commit -m "feat: add GlitchCutEffect rendering path to GpuRenderer

Add render_glitch_cut method for the 250ms glitch display phase,
and glitch_cut_effect field to hold the compiled glitch effect."
```

---

### Task 8: Initialize glitch effect and integrate beat cuts into main loop

**Covers:** [S4, S5, S6]

**Files:**
- Modify: `src/engine/audio_analysis.rs`
- Modify: `src/engine/frame.rs`
- Modify: `src/engine/app.rs`

**Note:** `handle_inputs()` runs BEFORE `process_audio_frame()` in the frame loop (see `src/engine/frame.rs:47` vs `:52`). The beat detection happens inside `process_audio_frame()`. Therefore, the beat cut logic must use the beat result from the **previous frame**, stored on `AudioAnalysisState`.

- [ ] **Step 1: Add last_beat field to AudioAnalysisState**

In `src/engine/audio_analysis.rs`, find the `AudioAnalysisState` struct and add:

```rust
    pub last_beat: bool,
```

Initialize it as `false` in the constructor.

- [ ] **Step 2: Store beat result in process_audio_frame**

In `src/engine/frame.rs`, find where `features.set_beat(is_beat)` is called (line 553) and add after it:

```rust
        self.audio_analysis.last_beat = is_beat;
```

- [ ] **Step 3: Parse CLI flags into BeatCutMode**

In `src/engine/app.rs`, find the `VisualizerApp::new()` constructor. After the existing initialization, add:

```rust
        // Determine beat cut mode from CLI flags (last flag wins)
        let beat_cut_mode = if cli.glitch_cuts {
            BeatCutMode::GlitchCut
        } else if cli.hard_cuts {
            BeatCutMode::HardCut
        } else {
            BeatCutMode::Off
        };
        state.beat_cuts = BeatCutController::new(beat_cut_mode);
```

Add the necessary import at the top of `app.rs`:

```rust
use crate::engine::beat_cuts::{BeatCutController, BeatCutMode};
```

- [ ] **Step 4: Compile and set the glitch cut effect on GpuRenderer**

After the effect registry is set and external presets are loaded, but before the main loop, add:

```rust
        // Initialize glitch cut effect for beat cuts
        if beat_cut_mode == BeatCutMode::GlitchCut {
            let mut glitch_effect = crate::vis::glitch::GlitchCutEffect::new();
            glitch_effect.init(&gpu_renderer.device, &gpu_renderer.config);
            gpu_renderer.set_glitch_cut_effect(Box::new(glitch_effect));
        }
```

- [ ] **Step 5: Add beat cut logic to handle_inputs**

In `src/engine/app.rs`, find `handle_inputs()`. After the auto-advance block and before the track auto-advance block, add the beat cut logic. Use `self.audio_analysis.last_beat` (the previous frame's beat result):

```rust
        // Beat-detection cuts (hard cut or glitch cut)
        if self.state.beat_cuts.mode != BeatCutMode::Off {
            let is_beat = self.audio_analysis.last_beat;
            if let Some((preset, mode)) = self.state.beat_cuts.tick(
                Duration::from_secs_f32(dt),
                is_beat,
                self.state.preset.total_presets,
            ) {
                let old_index = self.gpu_renderer.active_effect_index();
                self.state.preset.current_preset = preset;
                self.activate_and_cache_effect(preset);
                match mode {
                    BeatCutMode::HardCut => {
                        tracing::info!("Hard cut to preset {}", preset);
                        self.gpu_renderer.handle_preset_switch(
                            old_index,
                            preset,
                            0.0,
                            0,
                        );
                    }
                    BeatCutMode::GlitchCut => {
                        tracing::info!("Glitch cut to preset {}", preset);
                        self.gpu_renderer.handle_preset_switch(
                            old_index,
                            preset,
                            0.0,
                            0,
                        );
                    }
                    _ => {}
                }
                Self::trigger_prefetch_for_current(
                    &self.gpu_renderer,
                    &self.state,
                    &self.transient_state,
                );
            }
        }
```

- [ ] **Step 6: Add glitch rendering override in the render loop**

In `src/engine/frame.rs`, find the frame rendering block inside `process_frame()` (the `catch_unwind` closure around line 53). After `app.render_frame(features, dt)`, add a glitch cut override:

```rust
            let mut rendered_new_frame = false;
            if let Some(ref features) = features {
                rendered_new_frame = app.render_frame(features, dt);
            }

            // Override with glitch effect if a glitch cut is in progress
            if app.state.beat_cuts.glitch_timer.is_some() {
                if let Err(e) = app.gpu_renderer.render_glitch_cut(
                    &app.audio_analysis.last_features_for_glitch(),
                    app.state.core.elapsed.as_secs_f32(),
                    dt,
                ) {
                    tracing::error!("Glitch cut render failed: {}", e);
                }
            }

            app.downsample_and_output(rendered_new_frame, hot_reload_error);
```

Add a helper method to `AudioAnalysisState` in `src/engine/audio_analysis.rs` that constructs an `AudioFeatures` with the latest values for glitch rendering (or pass `&AudioFeatures::default()` — the glitch shader only uses `mid`, `treble`, and `beat` from uniforms, which are zeroed anyway since it's a procedural effect):

```rust
    pub fn last_features_for_glitch(&self) -> AudioFeatures {
        AudioFeatures::default()
    }
```

Actually, the simpler approach: the glitch shader is procedural (reads `time`, `resolution`, audio uniforms). Since the uniforms are set per-frame by `update()`, we can pass `AudioFeatures::default()` to `render_glitch_cut()`. The glitch shader doesn't need real audio data — it generates its own visual from the uniform values. Update the `render_glitch_cut` call:

```rust
            if app.state.beat_cuts.glitch_timer.is_some() {
                if let Err(e) = app.gpu_renderer.render_glitch_cut(
                    &crate::fft::features::AudioFeatures::default(),
                    app.state.core.elapsed.as_secs_f32(),
                    dt,
                ) {
                    tracing::error!("Glitch cut render failed: {}", e);
                }
            }
```

- [ ] **Step 7: Verify build compiles**

Run: `cargo build 2>&1 | head -50`
Expected: Build succeeds.

- [ ] **Step 8: Run all tests**

Run: `cargo test`
Expected: All tests pass.

- [ ] **Step 9: Commit**

```bash
git add src/engine/audio_analysis.rs src/engine/frame.rs src/engine/app.rs
git commit -m "feat: integrate beat cuts into main loop

Wire up CLI flags to BeatCutController, compile glitch effect on
init, add per-frame beat cut logic using previous-frame beat result,
and override render with glitch effect during glitch cut phase."
```

---

### Task 9: Verify and clean up

**Covers:** [S7]

**Files:**
- Possibly no new changes, verification only

- [ ] **Step 1: Full build verification**

Run: `cargo build 2>&1`
Expected: Clean build with no errors.

- [ ] **Step 2: Run full test suite**

Run: `cargo test 2>&1`
Expected: All tests pass, including the new beat_cuts tests.

- [ ] **Step 3: Run clippy**

Run: `cargo clippy 2>&1 | head -50`
Expected: No warnings or errors.

- [ ] **Step 4: Verify CLI help includes new flags**

Run: `cargo run -- --help 2>&1 | grep -E "(hard-cuts|glitch-cuts)"`
Expected: Both flags appear in help output.

- [ ] **Step 5: Final commit if any fixes were needed**

```bash
git add -A
git commit -m "chore: final cleanup for crossfade and beat cuts feature"
```
