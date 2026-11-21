//! Regression gate for the 2026-08-30 corpus-soak hidden errors: pack presets
//! that pass l-viz's standalone report but failed t-viz effect init when the
//! hlsl-to-wgsl hoister emitted a module-scope `var<private>` colliding with
//! an existing q-var copy (`redefinition of zoom`). The named presets must
//! compile, init, update and render through the real host path.
//!
//! Skips gracefully without a GPU adapter or without the pack checked out.

use std::path::Path;

use t_viz::renderer::{RenderConfig, TransitionSpeed};
use t_viz::shaders::{load_shader_as_effect, read_shader_source};
use t_viz::vis::effect_trait::VisualEffect;

/// The 15 presets `test_milkdrop_pack_full_validation` reported as
/// `compile/init error` on hardware (t-viz soak, 2026-08-30).
const PRESETS: &[&str] = &[
    "Flexi - ininity tap convolution roams copulatory negentropix nz.milk",
    "Flexi - ininity tap convolution roams copulatory negentropix.milk",
    "Flexi - ininity tap convolution roams flesh in the panmega.milk",
    "Zylot and FishBrain - I am the witch [flexi's vortex decay mix].milk",
    "chris grease organiq stymied parchment phlossidite logos holographeme flynn floyd.milk",
    "fishbrain and flexi - box of tricks 17 [moebius plus spiral mask] --- Isosceles edit.milk",
    "flexi - target practice-5-liquid-2-twitch-2.milk",
    "flexi - target practice-5-liquid-2-twitch.milk",
    "flexi - target practice-5-liquid-2.milk",
    "gwadeloag - phusillyty nz+ insultlaton surry.milk",
    "gwadeloag - phusillyty nz+ laundromathemartyrx qliniqal qredentialed adversity big oops (mercury alms).milk",
    "gwadeloag - phusillyty nz+ laundromathemartyrx qriple.milk",
    "gwadeloag - phusillyty nz+ laundromathemartyrx surry.milk",
    "gwadeloag - phusillyty nz+ laundromathemartyrx wag beggar gerund lobejective.milk",
    "gwadeloag - phusillyty nz+ limHongJiht surry.milk",
];

fn render_config() -> RenderConfig {
    RenderConfig {
        width: 800,
        height: 600,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    }
}

#[test]
#[ignore = "requires GPU and local preset pack"]
fn pack_hidden_error_presets_compile_init_render() {
    let (device, queue) = match pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::default(),
            display: None,
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .ok()?;
        adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .ok()
    }) {
        Some(dq) => dq,
        None => {
            eprintln!("No GPU adapter available — skipping pack init gate");
            return;
        }
    };

    let pack_dir = Path::new("../p-viz-preset-pack/milkdrop");
    if !pack_dir.is_dir() {
        eprintln!("p-viz-preset-pack not found — clone it as a sibling checkout to run");
        return;
    }

    let config = render_config();
    let render_target = t_viz::renderer::texture::create_render_texture(&device, &config);
    let intermediate_target = t_viz::renderer::texture::create_render_texture(&device, &config);
    let audio_texture = t_viz::renderer::texture::create_audio_texture(&device);
    let features = t_viz::fft::features::AudioFeatures {
        bins: [0.5; 512],
        waveform: [0.5; 512],
        ..Default::default()
    };

    let mut failures = Vec::new();
    for name in PRESETS {
        let path = pack_dir.join(name);
        let mut source = match read_shader_source(&path) {
            Ok(s) => s,
            Err(e) => {
                failures.push(format!("{name}: read: {e}"));
                continue;
            }
        };

        let loaded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            load_shader_as_effect(&mut source, &device, &config)
        }));
        let mut effect = match loaded {
            Ok(Ok(e)) => e,
            Ok(Err(e)) => {
                failures.push(format!("{name}: compile/init: {e}"));
                continue;
            }
            Err(_) => {
                failures.push(format!("{name}: panic during compile/init"));
                continue;
            }
        };

        // Two full frames: compute dispatch + render graph must submit cleanly.
        let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            effect.update(&queue, &features, 1.0, 0.016, (800, 600));
            effect.bind_textures(
                &device,
                &audio_texture.view,
                &audio_texture.view,
                &audio_texture.view,
                &render_target.view,
                &intermediate_target.view,
            );
            effect.render(
                &mut encoder,
                &render_target.view,
                Some(&intermediate_target.view),
                Some(&render_target.view),
            );
            queue.submit(std::iter::once(encoder.finish()));
        }));
        if rendered.is_err() {
            failures.push(format!("{name}: panic during update/render"));
        }
    }
    let _ = device.poll(wgpu::PollType::wait_indefinitely());

    assert!(
        failures.is_empty(),
        "hidden errors (compile/init/render) in pack presets: {failures:#?}"
    );
}
