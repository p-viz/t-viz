//! 0002 static-blob diagnostic: does the CPU engine move shape-0's
//! center across frames, and which path (flip/dual) does the loader pick?
//!
//! ```text
//! cargo test --test milkdrop_0002_diag -- --ignored --nocapture
//! ```

use std::path::Path;

const PRESET_PATH: &str = "../p-viz-preset-pack/milkdrop/MilkDrop2077.0002.milk";

#[test]
#[ignore = "0002 diagnostic; run with `cargo test --test milkdrop_0002_diag -- --ignored --nocapture`"]
fn diag_0002_cpu_motion_and_loader_path() {
    use l_viz::EngineAudio;
    use l_viz::MathEngine;

    let path = Path::new(PRESET_PATH);
    assert!(path.is_file(), "preset pack missing at {PRESET_PATH}");

    // ── Loader path introspection (needs a GPU device for pipelines) ──
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::default(),
        display: None,
    });
    if let Ok(adapter) =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
    {
        if let Ok((dev, _)) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        {
            let config = t_viz::renderer::RenderConfig {
                width: 480,
                height: 320,
                grid_width: 120,
                grid_height: 40,
                texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
                transition_speed: t_viz::renderer::TransitionSpeed::Standard,
                grid_refresh_rate: 60,
                enable_profiling: false,
            };
            let mut source = t_viz::shaders::read_shader_source(path).unwrap();
            match t_viz::shaders::load_shader_as_effect(&mut source, &dev, &config) {
                Ok(t_viz::vis::DynamicEffect::MilkDrop(milk)) => {
                    eprintln!(
                        "  loader: geometry_gpu_authoritative={} geometry_compute_active={}",
                        milk.geometry_gpu_authoritative(),
                        milk.geometry_compute_active()
                    );
                    let calls = milk.geometry_draw_calls_snapshot();
                    let total: u32 = calls.iter().map(|c| c.vertex_count).sum();
                    eprintln!(
                        "  loader: {} draw calls, {} total verts (capacity 65536)",
                        calls.len(),
                        total
                    );
                    for (i, dc) in calls.iter().enumerate().take(6) {
                        eprintln!(
                            "    draw[{i}] {} off={} count={}",
                            dc.pipeline_type, dc.vertex_offset, dc.vertex_count
                        );
                    }
                }
                Ok(_) => eprintln!("  loader: non-MilkDrop effect?!"),
                Err(e) => eprintln!("  loader: compile/init failed: {e}"),
            }
        } else {
            eprintln!("  loader: device request failed, CPU part still runs");
        }
    } else {
        eprintln!("  loader: no GPU adapter, CPU part still runs");
    }

    // ── CPU motion: 8 frames, steady audio, print shape-0 center ──
    let preset = t_viz::shaders::parse_milk_file(path).unwrap();
    let mut params = preset.params.clone();
    for (k, v) in &preset.q_vars {
        params.insert(k.clone(), *v);
    }
    let empty: [Vec<String>; 4] = [vec![], vec![], vec![], vec![]];
    let mut engine = MathEngine::new(
        &preset.per_frame_init_eqs,
        &preset.per_frame_eqs,
        &preset.per_vertex_eqs,
        &preset.custom_wave_init_eqs,
        &preset.custom_wave_per_frame_eqs,
        &preset.custom_wave_per_point_eqs,
        &empty,
        &preset.custom_shape_per_frame_eqs,
        params.clone(),
    );
    // Steady audio: bass/mid/treb mid-level, constant waveform.
    let mut features = EngineAudio {
        bass: 0.5,
        mid: 0.4,
        treble: 0.3,
        bass_rel: 0.5,
        mid_rel: 0.4,
        treble_rel: 0.3,
        ..Default::default()
    };
    for i in 0..512 {
        features.milkdrop_bins_l[i] = 0.3;
        features.milkdrop_bins_r[i] = 0.3;
        features.waveform_l[i] = 0.2 * (i as f32 / 511.0);
        features.waveform_r[i] = -0.2 * (i as f32 / 511.0);
    }

    for k in 0..8u32 {
        engine.run_per_frame(&features, k as f32 / 60.0, 1.0 / 60.0, (480, 320));
        let mut verts = Vec::new();
        let mut calls = Vec::new();
        engine.evaluate_custom_geometry(&features, &mut verts, &mut calls);
        let shape_calls: Vec<_> = calls
            .iter()
            .filter(|c| c.pipeline_type.starts_with("shape_fill"))
            .collect();
        let c0 = shape_calls.first().map(|c| c.vertex_offset as usize);
        let (cx, cy) = c0
            .and_then(|o| verts.get(o))
            .map(|v| (v.position[0], v.position[1]))
            .unwrap_or((f32::NAN, f32::NAN));
        eprintln!(
            "  cpu frame {k}: verts={} shape_draws={} shape0_center=({cx:+.5},{cy:+.5})",
            verts.len(),
            shape_calls.len()
        );
    }

    // ── Screen motion: 90 frames through GpuRenderer, diff 60 vs 89 ──
    {
        use t_viz::renderer::{GpuError, GpuRenderer};
        use t_viz::shaders::ShaderFormat;
        use t_viz::vis::EffectRegistry;

        let config = t_viz::renderer::RenderConfig {
            width: 480,
            height: 320,
            grid_width: 120,
            grid_height: 40,
            texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            transition_speed: t_viz::renderer::TransitionSpeed::Standard,
            grid_refresh_rate: 60,
            enable_profiling: false,
        };
        let mut gpu =
            pollster::block_on(GpuRenderer::new(&config)).expect("GpuRenderer initializes");
        let mut registry = EffectRegistry::new();
        registry.register_external(
            "MilkDrop2077.0002".to_string(),
            path.to_path_buf(),
            ShaderFormat::MilkDrop,
            None,
        );
        gpu.set_effect_registry(registry);
        let mut pixels = vec![0u8; (480 * 320 * 4) as usize];
        let mut snap_beat: Option<Vec<u8>> = None;
        let mut snap_late: Option<Vec<u8>> = None;
        let mut peak: u8 = 0;
        let mut peak_frame: usize = 0;
        let (mut bass_att, mut mid_att, mut treble_att) = (0.5f32, 0.5f32, 0.5f32);
        for frame in 0..120usize {
            let on_beat = frame % 45 < 3;
            let bass = if on_beat { 4.0 } else { 0.05 };
            let mut af = t_viz::fft::features::AudioFeatures {
                bins: [0.25; 512],
                waveform: [0.0; 512],
                ..Default::default()
            };
            af.bass = bass;
            af.mid = 0.4;
            af.treble = 0.3;
            af.total_energy = bass + 0.7;
            // MilkDrop path reads the _rel bands (see uniforms +
            // EngineAudio From impl); mirror the pulse into them.
            af.bass_rel = bass;
            af.mid_rel = 0.4;
            af.treble_rel = 0.3;
            af.total_energy_rel = bass + 0.7;
            bass_att = bass_att * 0.85 + bass * 0.15;
            mid_att = mid_att * 0.85 + 0.4 * 0.15;
            treble_att = treble_att * 0.85 + 0.3 * 0.15;
            af.set_milkdrop_attenuation(bass_att, mid_att, treble_att, af.total_energy);
            let dt = 1.0 / 60.0;
            gpu.render_frame(&af, frame as f32 * dt, dt, true)
                .expect("render_frame");
            match gpu.readback_pixels(&mut pixels) {
                Ok(()) => {
                    // Peak brightness across ALL frames (beats may be brief).
                    for px in pixels.as_chunks::<4>().0 {
                        let m = px[0].max(px[1]).max(px[2]);
                        if m > peak {
                            peak = m;
                            peak_frame = frame;
                        }
                    }
                    if frame == 46 {
                        snap_beat = Some(pixels.clone());
                    }
                    if frame == 91 {
                        snap_late = Some(pixels.clone());
                    }
                }
                Err(GpuError::NotReady) => {}
                Err(e) => panic!("readback: {e}"),
            }
            gpu.advance_readback_cycle();
        }
        let (a, b) = (snap_beat.expect("snap_beat"), snap_late.expect("snap_late"));
        let mut diff = 0usize;
        for (ca, cb) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
            let dr = (ca[0] as i32 - cb[0] as i32).abs();
            let dg = (ca[1] as i32 - cb[1] as i32).abs();
            let db = (ca[2] as i32 - cb[2] as i32).abs();
            if dr + dg + db > 3 {
                diff += 1;
            }
        }
        eprintln!(
            "  screen: peak={peak} at f{peak_frame}, diff46v91={diff}/{}",
            480 * 320
        );
    }
}

#[test]
#[ignore = "0002 center-forced variant; run with `cargo test --test milkdrop_0002_diag diag_0002_center_variant -- --ignored --nocapture`"]
fn diag_0002_center_variant() {
    use t_viz::renderer::{GpuError, GpuRenderer};
    use t_viz::shaders::ShaderFormat;
    use t_viz::vis::EffectRegistry;

    // Same preset but blobs pinned to center AFTER the wrap logic runs, so
    // the comp's 0.79 uv window sees them. If the screen lights up, the
    // warp/geometry/comp/echo chain is healthy and the 0002 gap is purely
    // the mx/my corner-trap (init semantics).
    let mut src = std::fs::read_to_string(PRESET_PATH).expect("preset reads");
    src.push_str("\nshape_0_per_frame25=mx = 0.5;\nshape_0_per_frame26=my = 0.5;\nshape_0_per_frame27=x = 0.5;\nshape_0_per_frame28=y = 0.5;\nshape_1_per_frame25=mx = 0.5;\nshape_1_per_frame26=my = 0.5;\nshape_1_per_frame27=x = 0.5;\nshape_1_per_frame28=y = 0.5;\n");
    let dir = std::env::temp_dir().join("t-viz-0002-diag");
    std::fs::create_dir_all(&dir).unwrap();
    let vpath = dir.join("0002_center.milk");
    std::fs::write(&vpath, &src).unwrap();

    let config = t_viz::renderer::RenderConfig {
        width: 480,
        height: 320,
        grid_width: 120,
        grid_height: 40,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: t_viz::renderer::TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };
    let mut gpu = pollster::block_on(GpuRenderer::new(&config)).expect("renderer");
    let mut registry = EffectRegistry::new();
    registry.register_external(
        "0002_center".to_string(),
        vpath,
        ShaderFormat::MilkDrop,
        None,
    );
    gpu.set_effect_registry(registry);
    let mut pixels = vec![0u8; (480 * 320 * 4) as usize];
    let mut peak: u8 = 0;
    let mut peak_frame = 0usize;
    let mut last_active = 0.0f32;
    let (mut bass_att, mut mid_att, mut treble_att) = (0.5f32, 0.5f32, 0.5f32);
    for frame in 0..120usize {
        let on_beat = frame % 45 < 3;
        let bass = if on_beat { 4.0 } else { 0.05 };
        let mut af = t_viz::fft::features::AudioFeatures {
            bins: [0.25; 512],
            waveform: [0.0; 512],
            ..Default::default()
        };
        af.bass = bass;
        af.mid = 0.4;
        af.treble = 0.3;
        af.total_energy = bass + 0.7;
        af.bass_rel = bass;
        af.mid_rel = 0.4;
        af.treble_rel = 0.3;
        af.total_energy_rel = bass + 0.7;
        bass_att = bass_att * 0.85 + bass * 0.15;
        mid_att = mid_att * 0.85 + 0.4 * 0.15;
        treble_att = treble_att * 0.85 + 0.3 * 0.15;
        af.set_milkdrop_attenuation(bass_att, mid_att, treble_att, af.total_energy);
        let dt = 1.0 / 60.0;
        gpu.render_frame(&af, frame as f32 * dt, dt, true)
            .expect("render_frame");
        if gpu.readback_pixels(&mut pixels).is_ok() {
            let mut active = 0usize;
            for px in pixels.as_chunks::<4>().0 {
                let m = px[0].max(px[1]).max(px[2]);
                if m > peak {
                    peak = m;
                    peak_frame = frame;
                }
                if m > 20 {
                    active += 1;
                }
            }
            if frame == 119 {
                last_active = active as f32 * 100.0 / (480 * 320) as f32;
            }
        } else if let Err(e) = gpu.readback_pixels(&mut pixels)
            && !matches!(e, GpuError::NotReady)
        {
            panic!("readback: {e}");
        }
        gpu.advance_readback_cycle();
    }
    eprintln!("  center-variant: peak={peak} at f{peak_frame}, active%@f119={last_active:.2}");
}

#[test]
#[ignore = "0002 stream readback; run with `cargo test --test milkdrop_0002_diag diag_0002_stream_readback -- --ignored --nocapture`"]
fn diag_0002_stream_readback() {
    use t_viz::renderer::texture::{copy_texture_to_readback_buffer, create_readback_buffer};
    use t_viz::renderer::texture::{create_audio_texture, create_render_texture};
    use t_viz::vis::dynamic_effect::DynamicEffect;
    use t_viz::vis::effect_trait::VisualEffect;

    let path = Path::new(PRESET_PATH);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::default(),
        display: None,
    });
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .expect("GPU adapter");
    let (dev, q) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .expect("device");
    let (w, h) = (480u32, 320u32);
    let config = t_viz::renderer::RenderConfig {
        width: w,
        height: h,
        grid_width: 120,
        grid_height: 40,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: t_viz::renderer::TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };
    let mut source = t_viz::shaders::read_shader_source(path).unwrap();
    let mut effect =
        t_viz::shaders::load_shader_as_effect(&mut source, &dev, &config).expect("compile+init");
    let DynamicEffect::MilkDrop(milk) = &mut effect else {
        panic!("expected MilkDrop variant");
    };
    eprintln!("  authoritative={}", milk.geometry_gpu_authoritative());

    let render_target = create_render_texture(&dev, &config);
    let intermediate_target = create_render_texture(&dev, &config);
    let audio_texture = create_audio_texture(&dev);
    let (mut bass_att, mut mid_att, mut treble_att) = (0.5f32, 0.5f32, 0.5f32);

    for frame in 0..50usize {
        let on_beat = frame % 45 < 3;
        let bass = if on_beat { 4.0 } else { 0.05 };
        let mut features = t_viz::fft::features::AudioFeatures {
            bins: [0.25; 512],
            waveform: [0.0; 512],
            ..Default::default()
        };
        features.bass = bass;
        features.mid = 0.4;
        features.treble = 0.3;
        features.total_energy = bass + 0.7;
        features.bass_rel = bass;
        features.mid_rel = 0.4;
        features.treble_rel = 0.3;
        features.total_energy_rel = bass + 0.7;
        bass_att = bass_att * 0.85 + bass * 0.15;
        mid_att = mid_att * 0.85 + 0.4 * 0.15;
        treble_att = treble_att * 0.85 + 0.3 * 0.15;
        features.set_milkdrop_attenuation(bass_att, mid_att, treble_att, features.total_energy);
        let dt = 1.0f32 / 60.0;
        milk.update(&q, &features, frame as f32 * dt, dt, (w, h));
        milk.bind_textures(
            &dev,
            &audio_texture.view,
            &audio_texture.view,
            &audio_texture.view,
            &render_target.view,
            &intermediate_target.view,
        );
        let mut encoder =
            dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let graph = milk.render_graph();
            let external = [("audio".to_string(), &audio_texture.view)];
            graph.execute_with_callback(
                &mut encoder,
                &render_target.view,
                &external,
                &features,
                |enc, node_name| {
                    if node_name == "Composite Pass" {
                        milk.render_blurs(enc, &dev);
                    }
                },
            );
        }
        q.submit(std::iter::once(encoder.finish()));
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());

        if frame != 46 {
            continue;
        }
        // Beat frame: dump stream head (shape-0 center + first corner),
        // plan header + first entries, draw calls, and target pixels.
        if let Some((vbuf, pbuf)) = milk.geometry_debug_buffers() {
            let pstage = dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("diag plan stage"),
                size: (64 * 4) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let vstage = dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("diag stream stage"),
                size: (64 * 4) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut enc =
                dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            enc.copy_buffer_to_buffer(&pbuf, 0, &pstage, 0, (64 * 4) as u64);
            enc.copy_buffer_to_buffer(&vbuf, 0, &vstage, 0, (64 * 4) as u64);
            q.submit(std::iter::once(enc.finish()));
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());
            pstage.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());
            {
                let view = pstage.slice(..).get_mapped_range().expect("map plan");
                let plan: Vec<u32> = bytemuck::cast_slice(&view).to_vec();
                eprintln!("  plan[0]={} first entries:", plan[0]);
                for e in 0..(plan[0] as usize).min(4) {
                    let b = 1 + e * 4;
                    eprintln!(
                        "    [{e}] slot={} inst={} base={} count={}",
                        plan[b],
                        plan[b + 1],
                        plan[b + 2],
                        plan[b + 3]
                    );
                }
            }
            pstage.unmap();
            vstage.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());
            {
                let view = vstage.slice(..).get_mapped_range().expect("map stream");
                let f: Vec<f32> = bytemuck::cast_slice(&view).to_vec();
                for v in [0usize, 1, 2] {
                    let b = v * 8;
                    eprintln!(
                        "    v{v} pos=({:+.4},{:+.4}) rgba=({:+.3},{:+.3},{:+.3},{:+.3})",
                        f[b],
                        f[b + 1],
                        f[b + 2],
                        f[b + 3],
                        f[b + 4],
                        f[b + 5]
                    );
                }
            }
            vstage.unmap();
            for (i, dc) in milk
                .geometry_draw_calls_snapshot()
                .iter()
                .enumerate()
                .take(4)
            {
                eprintln!(
                    "  draw[{i}] {} off={} count={}",
                    dc.pipeline_type, dc.vertex_offset, dc.vertex_count
                );
            }
        } else {
            eprintln!("  no geometry debug buffers");
        }
        let (buf, padded) = create_readback_buffer(&dev, w, h);
        let mut enc = dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        copy_texture_to_readback_buffer(&mut enc, &render_target.texture, &buf, w, h, padded);
        q.submit(std::iter::once(enc.finish()));
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());
        let view = buf.slice(..).get_mapped_range().expect("map target");
        let mut maxc = 0u8;
        let mut active = 0usize;
        for y in 0..h as usize {
            for x in 0..w as usize {
                let i = y * padded as usize + x * 4;
                let m = view[i].max(view[i + 1]).max(view[i + 2]);
                maxc = maxc.max(m);
                if m > 20 {
                    active += 1;
                }
            }
        }
        drop(view);
        buf.unmap();
        eprintln!(
            "  target f46: active%={:.2} max={maxc}",
            active as f32 * 100.0 / (w * h) as f32
        );
        // Feedback A/B + blur1 dumps: where does the geometry signal die?
        let graph = milk.render_graph();
        let mut dumps: Vec<(String, wgpu::Texture)> = vec![];
        if let Some((ta, tb)) = graph.feedback_textures.get("feedback") {
            dumps.push(("feedback A".into(), ta.clone()));
            dumps.push(("feedback B".into(), tb.clone()));
        }
        for (i, bt) in milk.blur_textures().iter().enumerate() {
            if let Some((tex, _)) = bt {
                dumps.push((format!("blur{}", i + 1), tex.clone()));
            }
        }
        for (name, tex) in dumps {
            let (tw, th) = if let Some(suffix) = name.strip_prefix("blur") {
                let lvl: u32 = suffix.parse().unwrap_or(1);
                let sizes = t_viz::renderer::texture::projectm_blur_sizes(w, h);
                sizes[(lvl.clamp(1, 3) - 1) as usize]
            } else {
                (w, h)
            };
            let (sbuf, spadded) = create_readback_buffer(&dev, tw, th);
            let mut senc =
                dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            copy_texture_to_readback_buffer(&mut senc, &tex, &sbuf, tw, th, spadded);
            q.submit(std::iter::once(senc.finish()));
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());
            sbuf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());
            let sview = sbuf.slice(..).get_mapped_range().expect("map dump");
            let mut sactive = 0usize;
            let mut smax = 0u8;
            for y in 0..th as usize {
                for x in 0..tw as usize {
                    let i = y * spadded as usize + x * 4;
                    let m = sview[i].max(sview[i + 1]).max(sview[i + 2]);
                    smax = smax.max(m);
                    if m > 20 {
                        sactive += 1;
                    }
                }
            }
            drop(sview);
            sbuf.unmap();
            eprintln!(
                "  {name:<12} active%={:>6.2} max={smax}",
                sactive as f32 * 100.0 / (tw * th) as f32
            );
        }
    }
}
