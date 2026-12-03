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

#[test]
#[ignore = "requires GPU and local preset-review corpus"]
fn test_render_preset_review_isf_multipass() {
    let config = RenderConfig {
        width: 160,
        height: 90,
        grid_width: 40,
        grid_height: 22,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let mut renderer = match pollster::block_on(GpuRenderer::new(&config)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Skipping GPU test (no adapter): {:?}", e);
            return;
        }
    };

    let mut paths = Vec::new();
    for sub in ["black", "static", "compilation"] {
        let dir = PathBuf::from(format!("../preset-review/isf/{sub}"));
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().is_some_and(|e| e == "zip" || e == "fs") {
                    paths.push((sub.to_string(), p));
                }
            }
        }
    }
    paths.sort_by(|a, b| a.1.cmp(&b.1));

    let band_energy = BandEnergy::default();
    let features = AudioFeatures::from_band_energy(&band_energy);
    let mut pixels = vec![0u8; (config.width * config.height * 4) as usize];

    let mut non_black = 0usize;
    let mut animated = 0usize;
    let mut black_list = Vec::new();
    let mut static_list = Vec::new();

    for (sub, path) in &paths {
        let fname = path.file_name().unwrap().to_str().unwrap();
        let mut registry = EffectRegistry::new();
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        registry.register_external(name, path.clone(), ShaderFormat::GlslGeneric, None);
        renderer.set_effect_registry(registry);

        let mut first_snap: Option<Vec<u8>> = None;
        let mut last_snap: Option<Vec<u8>> = None;
        for frame in 0..30 {
            let t = 5.0 + frame as f32 * 0.1;
            let _ = renderer.render_frame(&features, t, 0.1, false);
            renderer.advance_readback_cycle();
            if renderer.readback_pixels(&mut pixels).is_ok() && frame >= 3 {
                if first_snap.is_none() {
                    first_snap = Some(pixels.clone());
                }
                last_snap = Some(pixels.clone());
            }
        }

        let last = last_snap.clone().unwrap_or_default();
        let mut max_rgb = 0u8;
        let mut lit = 0usize;
        for px in last.as_chunks::<4>().0 {
            let m = px[0].max(px[1]).max(px[2]);
            if m > 2 {
                lit += 1;
            }
            max_rgb = max_rgb.max(m);
        }
        let mut max_diff = 0u8;
        if let (Some(a), Some(b)) = (&first_snap, &last_snap) {
            for (x, y) in a.iter().zip(b.iter()) {
                max_diff = max_diff.max(x.abs_diff(*y));
            }
        }
        if max_rgb > 2 {
            non_black += 1;
        } else {
            black_list.push(format!("{sub}/{fname}"));
        }
        if max_diff > 1 {
            animated += 1;
        } else {
            static_list.push(format!("{sub}/{fname} (max_rgb={max_rgb})"));
        }
        println!(
            "[{sub:<11}] {fname:<46} | max_rgb={max_rgb:>3} | lit={lit:>5} | delta={max_diff:>3}"
        );
    }
    println!(
        "\nSUMMARY: total={} | non_black={} | animated={}",
        paths.len(),
        non_black,
        animated
    );
    if !black_list.is_empty() {
        println!("STILL BLACK ({}): {:?}", black_list.len(), black_list);
    }
    if !static_list.is_empty() {
        println!("STILL STATIC ({}): {:?}", static_list.len(), static_list);
    }
}
