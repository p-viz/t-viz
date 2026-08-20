use std::path::PathBuf;
use t_viz::fft::bands::BandEnergy;
use t_viz::fft::features::AudioFeatures;
use t_viz::renderer::{GpuRenderer, RenderConfig, TransitionSpeed};
use t_viz::shaders::ShaderFormat;
use t_viz::vis::effect_registry::EffectRegistry;

#[test]
fn test_reproduce_isf_transition_crash() {
    let config = RenderConfig {
        width: 80,
        height: 48,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let has_gpu = pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::default(),
            display: None,
        });
        instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .is_ok()
    });

    if !has_gpu {
        eprintln!("SKIPPED (no GPU adapter available)");
        return;
    }

    let isf_presets = [
        "DiamondVision.zip",
        "plasmaglobe.zip",
        "Sculpture.zip",
        "Wolfenstein_3D.fs.zip",
        "z33d+.zip",
    ];

    let mut renderer = pollster::block_on(GpuRenderer::new(&config)).unwrap();
    let mut registry = EffectRegistry::new();

    for preset_name in &isf_presets {
        let preset_path = format!("presets/isf/{}", preset_name);
        let path = PathBuf::from(&preset_path);
        assert!(path.exists(), "Preset path exists: {}", preset_path);
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        registry.register_external(name, path, ShaderFormat::GlslGeneric, None);
    }
    renderer.set_effect_registry(registry);

    let band_energy = BandEnergy::default();
    let features = AudioFeatures::from_band_energy(&band_energy);

    // Sequence transitions between all 5 presets: 0 -> 1 -> 2 -> 3 -> 4 -> 0
    for i in 0..isf_presets.len() {
        let next_i = (i + 1) % isf_presets.len();
        println!(
            "Transitioning: {} ({}) -> {} ({})",
            i, isf_presets[i], next_i, isf_presets[next_i]
        );

        // Render steady frames
        for frame in 0..5 {
            let res = renderer.render_frame(
                &features,
                (i * 10 + frame) as f32 * 0.016,
                1.0 / 60.0,
                false,
            );
            assert!(
                res.is_ok(),
                "Frame render failed on preset {}: {:?}",
                i,
                res
            );
        }

        // Start transition
        renderer.handle_preset_switch(i, next_i, 0.5, 0);

        // Render frames during transition
        for frame in 0..10 {
            let res = renderer.render_frame(
                &features,
                (i * 10 + 5 + frame) as f32 * 0.016,
                1.0 / 60.0,
                false,
            );
            assert!(
                res.is_ok(),
                "Transition frame render failed {} -> {}: {:?}",
                i,
                next_i,
                res
            );
        }
    }
}
