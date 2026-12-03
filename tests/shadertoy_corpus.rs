use std::path::{Path, PathBuf};
use t_viz::fft::AudioFeatures;
use t_viz::renderer::gpu::GpuRenderer;
use t_viz::shaders::ShaderFormat;
use t_viz::shaders::loader::{RenderConfig, load_shader_as_effect, read_shader_source};
use t_viz::vis::effect_registry::EffectRegistry;

#[test]
#[ignore = "requires GPU and local preset pack"]
fn test_all_shadertoy_presets_diagnostics() {
    let (device, _queue, _has_gpu) = pollster::block_on(async {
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

    let dir = Path::new("../p-viz-preset-pack/shadertoy");
    let Ok(dir_entries) = std::fs::read_dir(dir) else {
        eprintln!(
            "preset pack not found at {} — clone p-viz-preset-pack as a sibling checkout to run",
            dir.display()
        );
        return;
    };
    let mut files: Vec<PathBuf> = dir_entries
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
#[ignore = "requires GPU and local preset pack"]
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
        "../p-viz-preset-pack/shadertoy/KarmaDeezy - Geometric Illusion Engine V2.zip",
        "../p-viz-preset-pack/shadertoy/BoringUna - Fork Fork Fork  BoringUna 811.zip",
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
#[ignore = "requires GPU and local preset pack"]
fn test_debug_single_shader() {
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

    let width = 800u32;
    let height = 600u32;
    let render_config = RenderConfig {
        width,
        height,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: t_viz::renderer::TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let target_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Analysis Target Texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let audio_texture = t_viz::renderer::texture::create_audio_texture(&device);

    let unpadded_bytes_per_row = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
    let staging_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Analysis Staging Buffer"),
        size: (padded_bytes_per_row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let preset_paths = [
        "../p-viz-preset-pack/shadertoy/z0rg - Pixels3000.zip",
        "../p-viz-preset-pack/shadertoy/slerpy - The Rainbow Scope.zip",
        "../p-viz-preset-pack/shadertoy/z0rg - Juno's position.zip",
        "../p-viz-preset-pack/shadertoy/ompuco - FFT Clock System.zip",
    ];

    for preset_path in &preset_paths {
        println!("==================================================");
        println!("DEBUGGING PRESET: {}", preset_path);
        let path = Path::new(preset_path);
        let mut source = read_shader_source(path).expect("read shader source");
        let mut effect = load_shader_as_effect(&mut source, &device, &render_config)
            .expect("load shader as effect");

        for frame in 0..180 {
            let t = frame as f32 * (1.0 / 60.0);
            let features = simulate_audio_features(t);

            audio_texture.write_combined_data(
                &queue,
                &features.linear_bins_l,
                &features.linear_bins_r,
                &features.waveform,
            );

            effect.update(&queue, &features, t, 1.0 / 60.0, (width, height));
            effect.bind_textures(
                &device,
                &audio_texture.view,
                &audio_texture.view,
                &audio_texture.view,
                &target_view,
                &target_view,
            );

            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Debug Frame Encoder"),
            });

            if let Some(graph) = effect.render_graph() {
                let external_textures = [("audio".to_string(), &audio_texture.view)];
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

            if frame == 0
                || frame == 1
                || frame == 10
                || frame == 60
                || frame == 120
                || frame == 179
            {
                encoder.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        texture: &target_tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: &staging_buffer,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(padded_bytes_per_row),
                            rows_per_image: Some(height),
                        },
                    },
                    wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                );

                queue.submit(std::iter::once(encoder.finish()));

                let slice = staging_buffer.slice(..);
                let (tx, rx) = std::sync::mpsc::channel();
                slice.map_async(wgpu::MapMode::Read, move |res| {
                    let _ = tx.send(res);
                });
                let _ = device.poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: None,
                });
                rx.recv().unwrap().unwrap();

                let mapped = slice.get_mapped_range().unwrap();
                let mut pixels = Vec::with_capacity((width * height * 4) as usize);
                for row in 0..height {
                    let start = (row * padded_bytes_per_row) as usize;
                    let end = start + unpadded_bytes_per_row as usize;
                    pixels.extend_from_slice(&mapped[start..end]);
                }
                drop(mapped);
                staging_buffer.unmap();

                let stats = analyze_frame_pixels(&pixels);
                println!(
                    "  Frame {:3} (t={:.2}s): max_b={}, avg_b={:.4}, is_black={}",
                    frame, t, stats.max_brightness, stats.avg_brightness, stats.is_black
                );
            } else {
                queue.submit(std::iter::once(encoder.finish()));
            }
        }
    }
}

#[test]
#[ignore = "requires GPU and local preset pack"]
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
        "../p-viz-preset-pack/shadertoy/KarmaDeezy - Geometric Illusion Engine V2.zip",
        "../p-viz-preset-pack/shadertoy/BoringUna - Fork Fork Fork  BoringUna 811.zip",
        "../p-viz-preset-pack/shadertoy/Antrague - Sonus.zip",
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
#[ignore = "requires GPU and local preset pack"]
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
        let preset_path = format!("../p-viz-preset-pack/shadertoy/{}", name);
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

#[derive(Debug, Clone, PartialEq)]
enum ShaderSymptom {
    SolidBlack {
        always_black: bool,
    },
    StaticImage {
        avg_brightness: f32,
        max_brightness: u8,
        pixel_diff: usize,
    },
    SolidFlatColor {
        color: [u8; 4],
    },
    BlackInitiallyThenAnimated {
        black_duration_secs: f32,
        pixel_diff: usize,
    },
    AnimatedPass {
        avg_brightness: f32,
        pixel_diff: usize,
    },
    LoadError(String),
    InitError(String),
}

fn simulate_audio_features(t: f32) -> AudioFeatures {
    let mut features = AudioFeatures::default();
    let bass = (0.5 + 0.4 * (t * std::f32::consts::PI * 2.0 * 1.5).sin()).clamp(0.0, 1.0);
    let mid = (0.4 + 0.3 * (t * std::f32::consts::PI * 2.0 * 3.0).cos()).clamp(0.0, 1.0);
    let treble = (0.3 + 0.2 * (t * std::f32::consts::PI * 2.0 * 6.0).sin()).clamp(0.0, 1.0);
    features.bass = bass;
    features.mid = mid;
    features.treble = treble;
    features.total_energy = bass + mid + treble;
    features.bass_rel = bass;
    features.mid_rel = mid;
    features.treble_rel = treble;
    features.total_energy_rel = features.total_energy;

    let mut bins_l = [0.0f32; 512];
    let mut bins_r = [0.0f32; 512];
    let mut wave = [0.0f32; 512];
    for i in 0..512 {
        let freq_norm = i as f32 / 512.0;
        let val = (1.0 - freq_norm * 0.75) * (0.5 + 0.5 * (t * 4.0 + freq_norm * 12.0).sin());
        bins_l[i] = val.clamp(0.0, 1.0);
        bins_r[i] = (val * 0.9 + 0.05).clamp(0.0, 1.0);
        wave[i] = (t * 12.0 + i as f32 * 0.08).sin() * 0.7;
    }
    features.set_bins(bins_l);
    features.set_linear_bins(bins_l, bins_r);
    features.set_waveforms(wave, wave, wave);
    features.set_i_audio_level(0.6, 0.6);
    features.set_i_date([2026.0, 8.0, 22.0, t]);
    features
}

struct FrameStats {
    is_black: bool,
    is_flat_color: bool,
    max_brightness: u8,
    avg_brightness: f32,
    first_pixel: [u8; 4],
}

fn analyze_frame_pixels(pixels: &[u8]) -> FrameStats {
    let mut max_b = 0u8;
    let mut sum_b = 0u64;
    let num_pixels = pixels.len() / 4;
    let first_pixel = [pixels[0], pixels[1], pixels[2], pixels[3]];
    let mut is_flat_color = true;

    for chunk in pixels.as_chunks::<4>().0 {
        let r = chunk[0];
        let g = chunk[1];
        let b = chunk[2];
        let max_rgb = r.max(g).max(b);
        if max_rgb > max_b {
            max_b = max_rgb;
        }
        sum_b += (r as u64 + g as u64 + b as u64) / 3;

        if is_flat_color && *chunk != first_pixel {
            is_flat_color = false;
        }
    }

    let avg_b = sum_b as f32 / (num_pixels as f32 * 255.0);
    FrameStats {
        is_black: max_b <= 1,
        is_flat_color,
        max_brightness: max_b,
        avg_brightness: avg_b,
        first_pixel,
    }
}

fn compute_pixel_diff(pixels_a: &[u8], pixels_b: &[u8]) -> usize {
    let mut diff_count = 0;
    for (ca, cb) in pixels_a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pixels_b.as_chunks::<4>().0)
    {
        let dr = (ca[0] as i32 - cb[0] as i32).abs();
        let dg = (ca[1] as i32 - cb[1] as i32).abs();
        let db = (ca[2] as i32 - cb[2] as i32).abs();
        if dr + dg + db > 3 {
            diff_count += 1;
        }
    }
    diff_count
}

#[test]
#[ignore = "requires a GPU adapter; run explicitly: cargo test --test shadertoy_corpus test_all_shadertoy_presets_render_and_classify -- --ignored"]
fn test_all_shadertoy_presets_render_and_classify() {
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
        eprintln!(
            "SKIPPED test_all_shadertoy_presets_render_and_classify: no GPU adapter available"
        );
        return;
    }
    let device = device.unwrap();
    let queue = queue.unwrap();

    let width = 800u32;
    let height = 600u32;
    let render_config = RenderConfig {
        width,
        height,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: t_viz::renderer::TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let target_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Analysis Target Texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let audio_texture = t_viz::renderer::texture::create_audio_texture(&device);

    let unpadded_bytes_per_row = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
    let staging_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Analysis Staging Buffer"),
        size: (padded_bytes_per_row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let dir = Path::new("../p-viz-preset-pack/shadertoy");
    let Ok(dir_entries) = std::fs::read_dir(dir) else {
        eprintln!(
            "preset pack not found at {} — clone p-viz-preset-pack as a sibling checkout to run",
            dir.display()
        );
        return;
    };
    let mut files: Vec<PathBuf> = dir_entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|ext| ext == "zip" || ext == "json" || ext == "fs")
        })
        .collect();
    files.sort();

    println!("============================================================");
    println!(
        "RUNNING 5-SECOND OFFSCREEN RENDERING ON {} PRESETS",
        files.len()
    );
    println!("============================================================");

    let sample_frames = [0, 60, 120, 180, 240, 299]; // 0s, 1s, 2s, 3s, 4s, 5s
    let total_frames = 300;
    let dt = 1.0f32 / 60.0f32;

    let mut results: Vec<(String, ShaderSymptom)> = Vec::new();
    let start_instant = std::time::Instant::now();

    for (idx, file) in files.iter().enumerate() {
        let name = file.file_name().unwrap().to_string_lossy().to_string();
        print!("[{:3}/{:3}] {:<55} ... ", idx + 1, files.len(), name);
        std::io::Write::flush(&mut std::io::stdout()).unwrap();

        let mut source = match read_shader_source(file) {
            Ok(s) => s,
            Err(e) => {
                println!("LOAD ERROR");
                results.push((name, ShaderSymptom::LoadError(e)));
                continue;
            }
        };

        let mut effect = match load_shader_as_effect(&mut source, &device, &render_config) {
            Ok(e) => e,
            Err(e) => {
                println!("INIT ERROR");
                results.push((name, ShaderSymptom::InitError(e)));
                continue;
            }
        };

        let mut sampled_pixels: std::collections::HashMap<usize, Vec<u8>> =
            std::collections::HashMap::new();

        for frame in 0..total_frames {
            let t = frame as f32 * dt;
            let features = simulate_audio_features(t);

            audio_texture.write_combined_data(
                &queue,
                &features.linear_bins_l,
                &features.linear_bins_r,
                &features.waveform,
            );

            effect.update(&queue, &features, t, dt, (width, height));
            effect.bind_textures(
                &device,
                &audio_texture.view,
                &audio_texture.view,
                &audio_texture.view,
                &target_view,
                &target_view,
            );

            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Analysis Frame Encoder"),
            });

            if let Some(graph) = effect.render_graph() {
                let external_textures = [("audio".to_string(), &audio_texture.view)];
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

            let is_sample = sample_frames.contains(&frame);
            if is_sample {
                encoder.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        texture: &target_tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: &staging_buffer,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(padded_bytes_per_row),
                            rows_per_image: Some(height),
                        },
                    },
                    wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                );
            }

            queue.submit(std::iter::once(encoder.finish()));

            if is_sample {
                let slice = staging_buffer.slice(..);
                let (tx, rx) = std::sync::mpsc::channel();
                slice.map_async(wgpu::MapMode::Read, move |res| {
                    let _ = tx.send(res);
                });
                let _ = device.poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: None,
                });
                rx.recv().unwrap().unwrap();

                let mapped = slice.get_mapped_range().unwrap();
                let mut pixels = Vec::with_capacity((width * height * 4) as usize);
                for row in 0..height {
                    let start = (row * padded_bytes_per_row) as usize;
                    let end = start + unpadded_bytes_per_row as usize;
                    pixels.extend_from_slice(&mapped[start..end]);
                }
                drop(mapped);
                staging_buffer.unmap();

                sampled_pixels.insert(frame, pixels);
            }
        }

        // Analyze frames
        let stats_0 = analyze_frame_pixels(&sampled_pixels[&0]);
        let stats_60 = analyze_frame_pixels(&sampled_pixels[&60]);
        let stats_120 = analyze_frame_pixels(&sampled_pixels[&120]);
        let stats_180 = analyze_frame_pixels(&sampled_pixels[&180]);
        let stats_240 = analyze_frame_pixels(&sampled_pixels[&240]);
        let stats_299 = analyze_frame_pixels(&sampled_pixels[&299]);

        let p180 = &sampled_pixels[&180];
        let p299 = &sampled_pixels[&299];
        let diff_180_299 = compute_pixel_diff(p180, p299);

        let total_pixel_count = (width * height) as usize;
        let diff_ratio = diff_180_299 as f32 / total_pixel_count as f32;

        let symptom = if stats_299.is_black {
            let always = stats_0.is_black
                && stats_60.is_black
                && stats_120.is_black
                && stats_180.is_black
                && stats_240.is_black;
            ShaderSymptom::SolidBlack {
                always_black: always,
            }
        } else if stats_299.is_flat_color {
            ShaderSymptom::SolidFlatColor {
                color: stats_299.first_pixel,
            }
        } else if diff_ratio < 0.001 {
            // Less than 0.1% pixels changed between 3.0s and 5.0s
            ShaderSymptom::StaticImage {
                avg_brightness: stats_299.avg_brightness,
                max_brightness: stats_299.max_brightness,
                pixel_diff: diff_180_299,
            }
        } else if stats_0.is_black {
            let duration = if stats_60.is_black {
                if stats_120.is_black {
                    if stats_180.is_black { 3.0 } else { 2.0 }
                } else {
                    1.0
                }
            } else {
                0.5
            };
            ShaderSymptom::BlackInitiallyThenAnimated {
                black_duration_secs: duration,
                pixel_diff: diff_180_299,
            }
        } else {
            ShaderSymptom::AnimatedPass {
                avg_brightness: stats_299.avg_brightness,
                pixel_diff: diff_180_299,
            }
        };

        match &symptom {
            ShaderSymptom::SolidBlack { always_black } => {
                println!(
                    "🔴 SOLID BLACK ({})",
                    if *always_black { "Always" } else { "Late" }
                );
            }
            ShaderSymptom::StaticImage {
                avg_brightness,
                max_brightness,
                pixel_diff,
            } => {
                println!(
                    "🟡 STATIC (diff: {} px, max_b: {}, avg: {:.2})",
                    pixel_diff, max_brightness, avg_brightness
                );
            }
            ShaderSymptom::SolidFlatColor { color } => {
                println!("🟠 FLAT COLOR ({:?})", color);
            }
            ShaderSymptom::BlackInitiallyThenAnimated {
                black_duration_secs,
                pixel_diff,
            } => {
                println!(
                    "🟢 OK (Black for ~{:.1}s, then animated diff: {})",
                    black_duration_secs, pixel_diff
                );
            }
            ShaderSymptom::AnimatedPass {
                avg_brightness,
                pixel_diff,
            } => {
                println!(
                    "🟢 OK / ANIMATED (avg_b: {:.2}, diff: {})",
                    avg_brightness, pixel_diff
                );
            }
            _ => {}
        }

        results.push((name, symptom));
    }

    let elapsed = start_instant.elapsed();

    // Grouping
    let mut solid_black = Vec::new();
    let mut static_images = Vec::new();
    let mut solid_flat = Vec::new();
    let mut initially_black = Vec::new();
    let mut animated_pass = Vec::new();
    let mut load_errors = Vec::new();
    let mut init_errors = Vec::new();

    for (name, sym) in &results {
        match sym {
            ShaderSymptom::SolidBlack { always_black } => {
                solid_black.push((name, *always_black));
            }
            ShaderSymptom::StaticImage {
                avg_brightness,
                max_brightness,
                pixel_diff,
            } => {
                static_images.push((name, *avg_brightness, *max_brightness, *pixel_diff));
            }
            ShaderSymptom::SolidFlatColor { color } => {
                solid_flat.push((name, *color));
            }
            ShaderSymptom::BlackInitiallyThenAnimated {
                black_duration_secs,
                pixel_diff,
            } => {
                initially_black.push((name, *black_duration_secs, *pixel_diff));
            }
            ShaderSymptom::AnimatedPass {
                avg_brightness,
                pixel_diff,
            } => {
                animated_pass.push((name, *avg_brightness, *pixel_diff));
            }
            ShaderSymptom::LoadError(e) => {
                load_errors.push((name, e));
            }
            ShaderSymptom::InitError(e) => {
                init_errors.push((name, e));
            }
        }
    }

    println!("\n============================================================");
    println!(
        "SHADERTOY RENDERING & SYMPTOMS SUMMARY (Total: {})",
        files.len()
    );
    println!("Completed in {:.2?}", elapsed);
    println!("============================================================");
    println!("🔴 Solid Black:              {}", solid_black.len());
    println!("🟡 Static (No Animation):    {}", static_images.len());
    println!("🟠 Flat Single Color:        {}", solid_flat.len());
    println!("🟢 Initially Black then OK:  {}", initially_black.len());
    println!("🟢 Fully Animated / Passing: {}", animated_pass.len());
    println!("⚠️  Load Errors:              {}", load_errors.len());
    println!("⚠️  Init Errors:              {}", init_errors.len());

    println!("\n============================================================");
    println!("🔴 SOLID BLACK SHADERS ({})", solid_black.len());
    println!("============================================================");
    for (name, always) in &solid_black {
        println!("  - {} (always: {})", name, always);
    }

    println!("\n============================================================");
    println!("🟡 STATIC / NON-ANIMATED SHADERS ({})", static_images.len());
    println!("============================================================");
    for (name, avg_b, max_b, diff) in &static_images {
        println!(
            "  - {} (avg_brightness: {:.3}, max_b: {}, pixel_diff: {})",
            name, avg_b, max_b, diff
        );
    }

    if !solid_flat.is_empty() {
        println!("\n============================================================");
        println!("🟠 FLAT COLOR SHADERS ({})", solid_flat.len());
        println!("============================================================");
        for (name, color) in &solid_flat {
            println!("  - {} (color: {:?})", name, color);
        }
    }

    if !initially_black.is_empty() {
        println!("\n============================================================");
        println!(
            "🟢 INITIALLY BLACK THEN ANIMATED ({})",
            initially_black.len()
        );
        println!("============================================================");
        for (name, dur, diff) in &initially_black {
            println!("  - {} (black for ~{:.1}s, diff: {})", name, dur, diff);
        }
    }

    // Write a markdown report file
    let mut md = String::new();
    md.push_str("# ShaderToy 5-Second Offscreen Render Analysis Report\n\n");
    md.push_str(&format!("- **Total Shaders Evaluated:** {}\n", files.len()));
    md.push_str(&format!("- **Test Duration:** {:.2?}\n", elapsed));
    md.push_str(&format!(
        "- **Solid Black Shaders:** {}\n",
        solid_black.len()
    ));
    md.push_str(&format!(
        "- **Static Shaders (No Animation):** {}\n",
        static_images.len()
    ));
    md.push_str(&format!(
        "- **Flat Single Color Shaders:** {}\n",
        solid_flat.len()
    ));
    md.push_str(&format!(
        "- **Initially Black then Animated:** {}\n",
        initially_black.len()
    ));
    md.push_str(&format!(
        "- **Animated / Fully Passing:** {}\n",
        animated_pass.len()
    ));
    md.push_str(&format!(
        "- **Load/Init Errors:** {}\n\n",
        load_errors.len() + init_errors.len()
    ));

    md.push_str("## 🔴 Solid Black Shaders\n\n");
    if solid_black.is_empty() {
        md.push_str("None.\n\n");
    } else {
        md.push_str("| # | Shader Name | Behavior |\n|---|---|---|\n");
        for (i, (name, always)) in solid_black.iter().enumerate() {
            md.push_str(&format!(
                "| {} | `{}` | {} |\n",
                i + 1,
                name,
                if *always {
                    "Solid black throughout 5s"
                } else {
                    "Became black"
                }
            ));
        }
        md.push('\n');
    }

    md.push_str("## 🟡 Static Shaders (Renders image but does not animate)\n\n");
    if static_images.is_empty() {
        md.push_str("None.\n\n");
    } else {
        md.push_str("| # | Shader Name | Avg Brightness | Max Brightness (0-255) | Pixel Delta (3s vs 5s) |\n|---|---|---|---|---|\n");
        for (i, (name, avg_b, max_b, diff)) in static_images.iter().enumerate() {
            md.push_str(&format!(
                "| {} | `{}` | {:.3} | {} | {} |\n",
                i + 1,
                name,
                avg_b,
                max_b,
                diff
            ));
        }
        md.push('\n');
    }

    if !solid_flat.is_empty() {
        md.push_str("## 🟠 Flat Single Color Shaders\n\n");
        md.push_str("| # | Shader Name | Color [R, G, B, A] |\n|---|---|---|\n");
        for (i, (name, color)) in solid_flat.iter().enumerate() {
            md.push_str(&format!("| {} | `{}` | `{:?}` |\n", i + 1, name, color));
        }
        md.push('\n');
    }

    if !initially_black.is_empty() {
        md.push_str("## 🟢 Shaders Black Initially but Successfully Render & Animate\n\n");
        md.push_str("| # | Shader Name | Initial Black Duration | Pixel Delta (3s vs 5s) |\n|---|---|---|---|\n");
        for (i, (name, dur, diff)) in initially_black.iter().enumerate() {
            md.push_str(&format!(
                "| {} | `{}` | ~{:.1}s | {} |\n",
                i + 1,
                name,
                dur,
                diff
            ));
        }
        md.push('\n');
    }

    let report_path = "shadertoy_render_analysis.md";
    std::fs::write(report_path, &md).expect("write report file");
    println!("\nWrote detailed markdown report to: {}", report_path);
}

#[test]
#[ignore = "requires GPU and local preset pack"]
fn test_ompuco_fft_clock_system_animates() {
    let path = Path::new("../p-viz-preset-pack/shadertoy/ompuco - FFT Clock System.zip");
    if !path.exists() {
        eprintln!("Skipping: {} not found", path.display());
        return;
    }
    let config = RenderConfig {
        width: 320,
        height: 180,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: t_viz::renderer::TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };
    let mut renderer = match pollster::block_on(GpuRenderer::new(&config)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Skipping (no GPU): {e:?}");
            return;
        }
    };
    let mut registry = EffectRegistry::new();
    registry.register_external(
        "ompuco - FFT Clock System".to_string(),
        path.to_path_buf(),
        ShaderFormat::GlslShaderToy,
        None,
    );
    renderer.set_effect_registry(registry);

    // Drive active FFT bins above Buffer A's 0.4 threshold so clocks advance.
    let mut features = AudioFeatures::default();
    for i in 0..512 {
        let v = 0.65 + 0.30 * ((i as f32 * 0.05).sin().abs());
        features.bins[i] = v;
        features.linear_bins_l[i] = v;
        features.linear_bins_r[i] = v;
    }

    let mut pixels = vec![0u8; (config.width * config.height * 4) as usize];
    let mut first_snap: Option<Vec<u8>> = None;
    let mut last_snap: Option<Vec<u8>> = None;
    for frame in 0..25 {
        let t = frame as f32 * 0.05;
        let _ = renderer.render_frame(&features, t, 0.05, false);
        renderer.advance_readback_cycle();
        if renderer.readback_pixels(&mut pixels).is_ok() && frame >= 3 {
            if first_snap.is_none() {
                first_snap = Some(pixels.clone());
            }
            last_snap = Some(pixels.clone());
        }
    }

    let a = first_snap.expect("first readback");
    let b = last_snap.expect("last readback");
    let max_rgb = b
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| px[0].max(px[1]).max(px[2]))
        .max()
        .unwrap_or(0);
    let max_diff = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0);
    println!("ompuco - FFT Clock System: max_rgb={max_rgb}, max_diff={max_diff}");
    assert!(max_rgb > 10, "clocks should render non-black");
    assert!(
        max_diff > 15,
        "clocks should animate across frames (got max_diff={max_diff})"
    );
}
