use std::path::{Path, PathBuf};
use t_viz::fft::AudioFeatures;
use t_viz::renderer::gpu::GpuRenderer;
use t_viz::shaders::ShaderFormat;
use t_viz::shaders::loader::{RenderConfig, load_shader_as_effect, read_shader_source};
use t_viz::vis::effect_registry::EffectRegistry;

#[test]
fn test_all_shadertoy_presets_diagnostics() {
    let (device, _queue, has_gpu) = pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::default(),
            display: None,
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await;
        if let Ok(adapter) = adapter {
            if let Ok((device, queue)) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
            {
                (Some(device), Some(queue), true)
            } else {
                (None, None, false)
            }
        } else {
            (None, None, false)
        }
    });

    let dir = Path::new("presets/shadertoy");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read presets/shadertoy")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|ext| ext == "zip" || ext == "json" || ext == "fs")
        })
        .collect();
    files.sort();

    println!("Found {} presets in {}", files.len(), dir.display());

    let render_config = RenderConfig {
        width: 800,
        height: 600,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: t_viz::renderer::TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let mut load_errors = Vec::new();
    let mut transpile_errors = Vec::new();
    let mut init_errors = Vec::new();
    let mut successes = 0;

    for file in &files {
        let name = file.file_name().unwrap().to_string_lossy();
        let mut source = match read_shader_source(file) {
            Ok(s) => s,
            Err(e) => {
                load_errors.push((name.to_string(), e));
                continue;
            }
        };

        if let Some(dev) = device.as_ref() {
            match load_shader_as_effect(&mut source, dev, &render_config) {
                Ok(_) => {
                    successes += 1;
                }
                Err(e) => {
                    init_errors.push((name.to_string(), e));
                }
            }
        } else {
            match l_viz::transpile_shadertoy(&source.source) {
                Ok(o) => {
                    if o.validated {
                        successes += 1;
                    } else {
                        transpile_errors.push((name.to_string(), o.error.unwrap_or_default()));
                    }
                }
                Err(e) => {
                    transpile_errors.push((name.to_string(), e));
                }
            }
        }
    }

    println!("================ RESULTS ================");
    println!("Total: {}", files.len());
    println!("Successes: {}", successes);
    println!("Load errors: {}", load_errors.len());
    println!("Transpile errors: {}", transpile_errors.len());
    println!("Init errors: {}", init_errors.len());
    println!("================ LOAD ERRORS ================");
    for (n, e) in &load_errors {
        println!("{}: {}", n, e);
    }
    println!("================ TRANSPILE ERRORS ================");
    for (n, e) in &transpile_errors {
        println!("{}: {}", n, e);
    }
    println!("================ INIT ERRORS ================");
    for (n, e) in &init_errors {
        println!("{}: {}", n, e);
    }
}

#[test]
fn test_render_karmadeezy_and_boringuna() {
    use t_viz::vis::effect_trait::VisualEffect;
    let (device, queue, has_gpu) = pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::default(),
            display: None,
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await;
        if let Ok(adapter) = adapter {
            if let Ok((device, queue)) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
            {
                (Some(device), Some(queue), true)
            } else {
                (None, None, false)
            }
        } else {
            (None, None, false)
        }
    });

    if !has_gpu {
        return;
    }
    let device = device.unwrap();
    let queue = queue.unwrap();

    let render_config = RenderConfig {
        width: 800,
        height: 600,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: t_viz::renderer::TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let target_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Target Texture"),
        size: wgpu::Extent3d {
            width: 800,
            height: 600,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let dummy_audio_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Audio Texture"),
        size: wgpu::Extent3d {
            width: 512,
            height: 2,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let audio_view = dummy_audio_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let test_presets = [
        "presets/shadertoy/KarmaDeezy - Geometric Illusion Engine V2.zip",
        "presets/shadertoy/BoringUna - Fork Fork Fork  BoringUna 811.zip",
    ];

    let features = t_viz::fft::features::AudioFeatures::default();

    for preset_path in &test_presets {
        println!("Testing preset: {}", preset_path);
        let path = Path::new(preset_path);
        if !path.exists() {
            println!("File not found: {}", preset_path);
            continue;
        }
        let mut source = read_shader_source(path).expect("read shader source");
        let mut effect = load_shader_as_effect(&mut source, &device, &render_config)
            .expect("load shader as effect");

        for frame in 0..120 {
            let t = frame as f32 * 0.016;
            effect.update(&queue, &features, t, 0.016, (800, 600));
            effect.bind_textures(
                &device,
                &audio_view,
                &audio_view,
                &audio_view,
                &target_view,
                &target_view,
            );

            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Test Encoder"),
            });

            if let Some(graph) = effect.render_graph() {
                let external_textures = [("audio".to_string(), &audio_view)];
                graph.execute_with_callback(
                    &mut encoder,
                    &target_view,
                    &external_textures,
                    &features,
                    |_enc, _node_name| {},
                );
            } else {
                effect.render(
                    &mut encoder,
                    &target_view,
                    Some(&target_view),
                    Some(&target_view),
                );
            }

            queue.submit(Some(encoder.finish()));
        }
        let _ = device.poll(wgpu::PollType::Poll);
        println!("Rendered 120 frames successfully: {}", preset_path);
    }
}

#[test]
fn test_shadertoy_transitions_karmadeezy_boringuna() {
    use t_viz::fft::bands::BandEnergy;
    use t_viz::fft::features::AudioFeatures;
    use t_viz::renderer::{GpuRenderer, RenderConfig, TransitionSpeed};
    use t_viz::vis::effect_registry::EffectRegistry;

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
        return;
    }

    let presets = [
        "presets/shadertoy/KarmaDeezy - Geometric Illusion Engine V2.zip",
        "presets/shadertoy/BoringUna - Fork Fork Fork  BoringUna 811.zip",
        "presets/shadertoy/Antrague - Sonus.zip",
    ];

    let mut renderer = pollster::block_on(GpuRenderer::new(&config)).unwrap();
    let mut registry = EffectRegistry::new();

    for preset_path in &presets {
        let path = PathBuf::from(preset_path);
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        registry.register_external(name, path, ShaderFormat::GlslShaderToy, None);
    }
    renderer.set_effect_registry(registry);

    let band_energy = BandEnergy::default();
    let features = AudioFeatures::from_band_energy(&band_energy);

    for i in 0..presets.len() {
        let next_i = (i + 1) % presets.len();
        println!("Transitioning: {} -> {}", presets[i], presets[next_i]);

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

        renderer.handle_preset_switch(i, next_i, 0.5, 0);

        for frame in 0..10 {
            let res = renderer.render_frame(
                &features,
                (i * 10 + 5 + frame) as f32 * 0.016,
                1.0 / 60.0,
                false,
            );
            assert!(
                res.is_ok(),
                "Transition frame failed {} -> {}: {:?}",
                i,
                next_i,
                res
            );
        }
    }
}

#[test]
fn test_problematic_15_shaders() {
    let (device, queue, has_gpu) = pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::default(),
            display: None,
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await;
        if let Ok(adapter) = adapter {
            if let Ok((device, queue)) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
            {
                (Some(device), Some(queue), true)
            } else {
                (None, None, false)
            }
        } else {
            (None, None, false)
        }
    });

    if !has_gpu {
        return;
    }
    let _device = device.unwrap();
    let _queue = queue.unwrap();

    let render_config = RenderConfig {
        width: 800,
        height: 600,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: t_viz::renderer::TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let problematic = [
        "Panguin8281 - Fork  Echev Panguin828 406.zip",
        "PatriRouth - Fork Fractal Au PatriRouth 746.zip",
        "NikolaErceg - Fork Inside nuc NikolaErce 064.zip",
        "TeXmExDeX - Fork Undulating TeXmExDeX 907.zip",
        "belisoful - Waveform Microphone.zip",
        "bottelini - Fork It is alive...with music 2.zip",
        "dj_afroedi - vision on line.zip",
        "fields37 - FabriceNeyret2 shaking grid remx.zip",
        "sleeplessmonk - Fork OZORA FEST sleeplessm 377.zip",
        "sleeplessmonk - Fork OZORA FEST sleeplessm 101.zip",
        "sleeplessmonk - Fork OZORA FEST sleeplessm 181.zip",
        "BoringUna - Fork Fork Fork  BoringUna 811.zip",
        "NikolaErceg - Fork Sound Cand NikolaErce 743.zip",
        "NikolaErceg - Fork Fractal 77 NikolaErce 454.zip",
        "Pangoline - Fork Revision Q Pangoline 116.zip",
    ];

    let mut renderer =
        pollster::block_on(GpuRenderer::new(&render_config)).expect("create renderer");
    let mut registry = EffectRegistry::new();

    for name in &problematic {
        let preset_path = format!("presets/shadertoy/{}", name);
        let path = Path::new(&preset_path);
        assert!(path.exists(), "File not found: {}", preset_path);
        registry.register_external(
            name.to_string(),
            path.to_path_buf(),
            ShaderFormat::GlslShaderToy,
            None,
        );
    }
    registry.init_all(&renderer.device, &render_config);
    renderer.set_effect_registry(registry);

    let features = AudioFeatures::default();

    println!("Rendering 10 frames and transitions for each of the 15 shaders...");
    for i in 0..problematic.len() {
        let next_i = (i + 1) % problematic.len();
        println!("  Testing preset [{}] {}:", i, problematic[i]);

        // Render steady frames
        for frame in 0..10 {
            let res =
                renderer.render_frame(&features, (i * 20 + frame) as f32 * 0.016, 0.016, false);
            assert!(
                res.is_ok(),
                "Frame render failed on preset {} ({}): {:?}",
                i,
                problematic[i],
                res
            );
        }

        // Trigger transition
        println!(
            "  Transitioning {} -> {}...",
            problematic[i], problematic[next_i]
        );
        renderer.handle_preset_switch(i, next_i, 0.25, 0);

        for frame in 0..15 {
            let res = renderer.render_frame(
                &features,
                (i * 20 + 10 + frame) as f32 * 0.016,
                0.016,
                false,
            );
            assert!(
                res.is_ok(),
                "Transition frame failed {} -> {}: {:?}",
                problematic[i],
                problematic[next_i],
                res
            );
        }
    }
    println!("ALL 15 PROBLEMATIC SHADERS RENDERED AND TRANSITIONED PERFECTLY!");
}
