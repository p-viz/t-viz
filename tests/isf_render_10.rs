use std::path::PathBuf;
use t_viz::fft::bands::BandEnergy;
use t_viz::fft::features::AudioFeatures;
use t_viz::renderer::{GpuRenderer, RenderConfig, TransitionSpeed};
use t_viz::shaders::ShaderFormat;
use t_viz::vis::effect_registry::EffectRegistry;

#[test]
#[ignore = "requires GPU and local preset pack"]
fn test_render_10_isf_shaders() {
    let config = RenderConfig {
        width: 1920,
        height: 1080,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let isf_presets = [
        "BitStreamer.zip",
        "Cubes.zip",
        "Cubes+Spheres.zip",
        "DotWorld.zip",
        "FluidDynamics.zip",
        "HoleWorld1.zip",
        "Jazz Universe.zip",
        "VoxelEngine.zip",
        "PhiPiSpiral.zip",
        "RepeatedObjects.zip",
    ];

    let band_energy = BandEnergy::default();
    let features = AudioFeatures::from_band_energy(&band_energy);

    for preset_name in &isf_presets {
        let mut renderer = match pollster::block_on(GpuRenderer::new(&config)) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("Skipping GPU test (no adapter): {:?}", e);
                return;
            }
        };

        let preset_path = format!("../p-viz-preset-pack/isf/{}", preset_name);
        let path = PathBuf::from(&preset_path);
        if !path.exists() {
            println!("[{preset_name}] MISSING FILE");
            continue;
        }

        let mut registry = EffectRegistry::new();
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        registry.register_external(name, path, ShaderFormat::GlslGeneric, None);
        renderer.set_effect_registry(registry);

        // Render a few frames
        let mut pixels = vec![0u8; (config.width * config.height * 4) as usize];
        let mut max_val = 0u8;
        let mut non_zero_count = 0usize;

        for frame in 1..=5 {
            let t = frame as f32 * 0.1;
            let _ = renderer.render_frame(&features, t, 0.016, false);
            renderer.advance_readback_cycle();
            if renderer.readback_pixels(&mut pixels).is_ok() {
                for chunk in pixels.as_chunks::<4>().0 {
                    let r = chunk[0];
                    let g = chunk[1];
                    let b = chunk[2];
                    if r > 0 || g > 0 || b > 0 {
                        non_zero_count += 1;
                    }
                    max_val = max_val.max(r).max(g).max(b);
                }
            }
        }

        println!(
            "PRESET: {:<25} | Max RGB: {:>3} | Non-zero pixels: {:>6}/{}",
            preset_name,
            max_val,
            non_zero_count,
            config.width * config.height * 4
        );
    }
}
