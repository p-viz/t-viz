use std::path::{Path, PathBuf};
use t_viz::fft::AudioFeatures;
use t_viz::renderer::gpu::GpuRenderer;
use t_viz::shaders::ShaderFormat;
use t_viz::shaders::loader::{RenderConfig, load_shader_as_effect, read_shader_source};
use t_viz::vis::effect_registry::EffectRegistry;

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
            let mut required_features = wgpu::Features::empty();
            if adapter
                .features()
                .contains(wgpu::Features::FLOAT32_FILTERABLE)
            {
                required_features |= wgpu::Features::FLOAT32_FILTERABLE;
            }
            if let Ok((device, queue)) = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    required_features,
                    ..wgpu::DeviceDescriptor::default()
                })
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
    let filters: Vec<String> = std::env::var("T_VIZ_SHADERTOY_FILTER")
        .ok()
        .map(|v| {
            v.split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let limit: Option<usize> = std::env::var("T_VIZ_SHADERTOY_LIMIT")
        .ok()
        .and_then(|v| v.parse().ok());

    let mut files: Vec<PathBuf> = dir_entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|ext| ext == "zip" || ext == "json" || ext == "fs")
        })
        .filter(|p| {
            filters.is_empty() || {
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                filters.iter().any(|f| name.contains(f))
            }
        })
        .collect();
    files.sort();
    let limited = if let Some(n) = limit {
        let was_trimmed = n < files.len();
        files.truncate(n);
        was_trimmed
    } else {
        false
    };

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

    // Write structured JSON report to target/ (aligned with milkdrop/isf visual classifiers)
    let report = serde_json::json!({
        "harness": "shadertoy-5s-sampled",
        "total": files.len(),
        "frames": total_frames,
        "width": width,
        "height": height,
        "duration_secs": elapsed.as_secs_f64(),
        "animated": animated_pass.len(),
        "animated_names": animated_pass.iter().map(|(n, _, _)| n.as_str()).collect::<Vec<_>>(),
        "initially_black": initially_black.iter().map(|(n, dur, diff)| serde_json::json!({
            "name": n,
            "black_duration_secs": dur,
            "pixel_diff": diff,
        })).collect::<Vec<_>>(),
        "black": solid_black.iter().map(|(n, always)| serde_json::json!({
            "name": n,
            "always_black": always,
        })).collect::<Vec<_>>(),
        "static": static_images.iter().map(|(n, avg_b, max_b, diff)| serde_json::json!({
            "name": n,
            "avg_brightness": avg_b,
            "max_brightness": max_b,
            "pixel_diff": diff,
        })).collect::<Vec<_>>(),
        "flat": solid_flat.iter().map(|(n, color)| serde_json::json!({
            "name": n,
            "color": color,
        })).collect::<Vec<_>>(),
        "errors": load_errors
            .iter()
            .map(|(n, e)| serde_json::json!({"name": n, "stage": "load", "error": e}))
            .chain(
                init_errors
                    .iter()
                    .map(|(n, e)| serde_json::json!({"name": n, "stage": "init", "error": e})),
            )
            .collect::<Vec<_>>(),
    });
    let report_path = if filters.is_empty() && !limited {
        Path::new("target/shadertoy-visual-classification.json")
    } else {
        Path::new("target/shadertoy-visual-classification-filtered.json")
    };
    let _ = std::fs::create_dir_all("target");
    let json = serde_json::to_string_pretty(&report).expect("serialize shadertoy report");
    std::fs::write(report_path, json).expect("write shadertoy classification JSON");
    println!("\nWrote JSON report to: {}", report_path.display());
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
