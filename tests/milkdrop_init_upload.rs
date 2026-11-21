//! Regression gate for GPU geometry state init upload (RENDER-CONTRACT
//! §12): `*_init` snapshots must seed the geometry state buffer (binding
//! 32), not zeros. Uses a pack preset whose wave init assigns distinctive
//! non-zero state (`mx=.5`), asserting the values flow loader → effect.
//!
//! Skips gracefully without a GPU adapter or without the pack checked out.

use std::path::Path;

use t_viz::renderer::{RenderConfig, TransitionSpeed};
use t_viz::shaders::{load_shader_as_effect, read_shader_source};
use t_viz::vis::effect_trait::VisualEffect;

/// Pack preset with distinctive wave-init state (`wave_2_init*: mx=.5,
/// my=.5, md=2`, consumed by wave_2's per-point program).
const PRESET: &str = "../p-viz-preset-pack/milkdrop/61 hog rot nothing works.milk";

#[test]
#[ignore = "requires GPU and local preset pack"]
fn geometry_state_init_reaches_effect() {
    let path = Path::new(PRESET);
    if !path.is_file() {
        eprintln!("SKIPPED: preset pack not found at {PRESET}");
        return;
    }
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::default(),
        display: None,
    });
    let Some(adapter) =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()
    else {
        eprintln!("SKIPPED geometry_state_init_reaches_effect: no GPU adapter");
        return;
    };
    let Ok((device, queue)) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
    else {
        eprintln!("SKIPPED geometry_state_init_reaches_effect: no device");
        return;
    };

    let config = RenderConfig {
        width: 480,
        height: 320,
        grid_width: 120,
        grid_height: 40,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };
    let mut source = read_shader_source(path).expect("preset reads");
    let mut effect = load_shader_as_effect(&mut source, &device, &config).expect("compile+init");

    // Sizing invariant: the init vector always matches the buffer layout.
    assert_eq!(
        source.cached_geometry_state_init.len(),
        source.cached_geometry_state_slots as usize,
        "init vector must size the state buffer exactly"
    );
    // Value flow: the distinctive `mx=.5` wave init must be present (zeroed
    // buffers or dropped init equations both fail this).
    assert!(
        source
            .cached_geometry_state_init
            .iter()
            .any(|v| (*v - 0.5).abs() < 1e-6),
        "wave init mx=.5 missing from state init: {:?}",
        source.cached_geometry_state_init
    );

    // Frames must update + render cleanly with the seeded buffer bound.
    let render_target = t_viz::renderer::texture::create_render_texture(&device, &config);
    let intermediate_target = t_viz::renderer::texture::create_render_texture(&device, &config);
    let audio_texture = t_viz::renderer::texture::create_audio_texture(&device);
    let features = t_viz::fft::features::AudioFeatures {
        bins: [0.5; 512],
        waveform: [0.5; 512],
        ..Default::default()
    };
    for frame in 0..5 {
        effect.update(
            &queue,
            &features,
            frame as f32 / 60.0,
            1.0 / 60.0,
            (480, 320),
        );
        effect.bind_textures(
            &device,
            &audio_texture.view,
            &audio_texture.view,
            &audio_texture.view,
            &render_target.view,
            &intermediate_target.view,
        );
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        effect.render(
            &mut encoder,
            &render_target.view,
            Some(&intermediate_target.view),
            Some(&render_target.view),
        );
        queue.submit(std::iter::once(encoder.finish()));
    }
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
}
