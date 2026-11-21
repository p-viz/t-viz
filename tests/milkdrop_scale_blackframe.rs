//! Diagnostic for the MilkDrop2077.0009 "constant black screen at low render
//! scale" report. Drives the REAL production path — `GpuRenderer::render_frame`
//! (render graph: decay -> geometry -> warp -> composite with feedback
//! ping-pong, blur chain, GPU per-frame math) — at several resolutions (the
//! t-viz `--scale` sizing formula `w = grid_w*scale`, `h = grid_h*scale*2` for
//! a 120x40 terminal, plus the g-viz reference 1280x720) with identical
//! beat-pulsing synthetic audio, and histograms the readback per frame.
//!
//! Interpretation (--nocapture):
//! - If `active%` (pixels with max channel > 20) is ~0 at small sizes but
//!   non-zero at 1280x720, the black frame is produced UPSTREAM of the
//!   terminal conversion, exonerating convert.rs.
//! - `peak` is the highest single-frame active%; the preset's blobs are
//!   flash-gated, so occasional spikes are expected even when healthy.

use std::path::PathBuf;

use t_viz::fft::features::AudioFeatures;
use t_viz::renderer::{GpuError, GpuRenderer, RenderConfig, TransitionSpeed};
use t_viz::shaders::{ShaderFormat, load_shader_as_effect, read_shader_source};
use t_viz::vis::EffectRegistry;

const PRESET_PATH: &str = "../p-viz-preset-pack/milkdrop/MilkDrop2077.0009.milk";
const FRAMES: usize = 180;

fn frame_count() -> usize {
    std::env::var("T_VIZ_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(FRAMES)
}
const BEAT_PERIOD: usize = 45;

/// Control A: comp paints the whole screen red — the render graph and readback
/// must be non-black at every resolution, or the harness itself is broken.
const CONTROL_RED: &str = "\
[preset00]
fDecay=1.0
per_frame_1=zoom = 1.0;
warp_1=`shader_body { ret = tex2D(sampler_main, uv).xyz; }
comp_1=`shader_body { ret = float3(1.0, 0.0, 0.0); }
";

/// Control B: always-visible bright blob (geometry pass) + passthrough comp —
/// isolates geometry/feedback behavior at small resolutions.
const CONTROL_BLOB: &str = "\
[preset00]
fDecay=1.0
per_frame_1=zoom = 1.0;
shapecode_0_enabled=1
shapecode_0_sides=32
shapecode_0_x=0.5
shapecode_0_y=0.5
shapecode_0_rad=0.4
shapecode_0_r=1.0
shapecode_0_g=1.0
shapecode_0_b=0.0
shapecode_0_a=1.0
shapecode_0_a2=1.0
warp_1=`shader_body { ret = tex2D(sampler_main, uv).xyz; }
comp_1=`shader_body { ret = tex2D(sampler_main, uv).xyz; }
";

/// Control C: TWO baked shapes at non-zero stream offsets — red at x=0.25,
/// green at x=0.75. If the second shape renders with scrambled colors, the
/// draw-plan base offsets disagree with the kernel's 8-float vertex stride.
const CONTROL_TWO: &str = "\
[preset00]
fDecay=1.0
per_frame_1=zoom = 1.0;
shapecode_0_enabled=1
shapecode_0_sides=32
shapecode_0_x=0.25
shapecode_0_y=0.5
shapecode_0_rad=0.3
shapecode_0_r=1.0
shapecode_0_g=0.0
shapecode_0_b=0.0
shapecode_0_a=1.0
shapecode_0_a2=1.0
shapecode_1_enabled=1
shapecode_1_sides=32
shapecode_1_x=0.75
shapecode_1_y=0.5
shapecode_1_rad=0.3
shapecode_1_r=0.0
shapecode_1_g=1.0
shapecode_1_b=0.0
shapecode_1_a=1.0
shapecode_1_a2=1.0
warp_1=`shader_body { ret = tex2D(sampler_main, uv).xyz; }
comp_1=`shader_body { ret = tex2D(sampler_main, uv).xyz; }
";

fn render_config(width: u32, height: u32) -> RenderConfig {
    RenderConfig {
        width,
        height,
        grid_width: (width / 4).max(1),
        grid_height: (height / 8).max(1),
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    }
}

/// Beat-pulsing synthetic features: strong bass transient every BEAT_PERIOD
/// frames so the preset's `q3` volume-ratio gate can open (it needs
/// `q3 > 1.26`, i.e. current volume above its rolling average).
fn pulse_features(
    frame: usize,
    bass_att: &mut f32,
    mid_att: &mut f32,
    treble_att: &mut f32,
) -> AudioFeatures {
    let on_beat = frame % BEAT_PERIOD < 3;
    let bass = if on_beat { 4.0 } else { 0.05 };
    let mid = if on_beat {
        1.5
    } else {
        0.1 + 0.02 * (frame as f32 * 0.11).sin()
    };
    let treble = if on_beat {
        1.2
    } else {
        0.05 + 0.02 * (frame as f32 * 0.23).sin()
    };
    *bass_att = *bass_att * 0.85 + bass * 0.15;
    *mid_att = *mid_att * 0.85 + mid * 0.15;
    *treble_att = *treble_att * 0.85 + treble * 0.15;

    let mut f = AudioFeatures {
        bins: [0.25; 512],
        waveform: [0.0; 512],
        ..Default::default()
    };
    f.bass = bass;
    f.mid = mid;
    f.treble = treble;
    f.total_energy = bass + mid + treble;
    // The MilkDrop path (uniforms + EngineAudio) reads the _rel bands, so
    // mirror the synthetic pulse into them; otherwise audio gates see zeros.
    f.bass_rel = bass;
    f.mid_rel = mid;
    f.treble_rel = treble;
    f.total_energy_rel = bass + mid + treble;
    for (i, bin) in f.bins.iter_mut().enumerate() {
        *bin = if i < 128 {
            0.25 + 0.55 * bass / 2.5
        } else {
            0.2
        };
    }
    for (i, s) in f.waveform.iter_mut().enumerate() {
        *s = ((i as f32 / 512.0) * std::f32::consts::TAU * 8.0).sin() * (0.2 + bass / 5.0);
    }
    f.set_milkdrop_attenuation(*bass_att, *mid_att, *treble_att, f.total_energy);
    f
}

#[derive(Clone, Copy)]
struct FrameStats {
    active_pct: f32,
    bright_pct: f32,
    max_channel: u8,
}

fn frame_stats(pixels: &[u8]) -> FrameStats {
    let total = pixels.len() / 4;
    let mut active = 0usize;
    let mut bright = 0usize;
    let mut max_channel = 0u8;
    for px in pixels.as_chunks::<4>().0 {
        let m = px[0].max(px[1]).max(px[2]);
        if m > 20 {
            active += 1;
        }
        if m > 200 {
            bright += 1;
        }
        max_channel = max_channel.max(m);
    }
    FrameStats {
        active_pct: active as f32 * 100.0 / total as f32,
        bright_pct: bright as f32 * 100.0 / total as f32,
        max_channel,
    }
}

fn run_resolution_preset(preset_source: Option<&str>, width: u32, height: u32) -> Vec<FrameStats> {
    let config = render_config(width, height);
    let mut gpu = pollster::block_on(GpuRenderer::new(&config)).expect("GpuRenderer initializes");
    let mut registry = EffectRegistry::new();
    match preset_source {
        Some(src) => {
            let dir = std::env::temp_dir().join("t-viz-blackframe-diag");
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("diag_{}_{}.milk", width, std::process::id()));
            std::fs::write(&path, src).unwrap();
            registry.register_external("control".to_string(), path, ShaderFormat::MilkDrop, None);
        }
        None => {
            registry.register_external(
                "MilkDrop2077.0009".to_string(),
                PathBuf::from(PRESET_PATH),
                ShaderFormat::MilkDrop,
                None,
            );
        }
    }
    gpu.set_effect_registry(registry);

    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let frames = frame_count();
    let mut stats = Vec::with_capacity(frames);
    let (mut bass_att, mut mid_att, mut treble_att) = (0.5f32, 0.5f32, 0.5f32);
    for frame in 0..frames {
        let features = pulse_features(frame, &mut bass_att, &mut mid_att, &mut treble_att);
        let dt = 1.0 / 60.0;
        let time = frame as f32 * dt;
        gpu.render_frame(&features, time, dt, true)
            .expect("render_frame succeeds");

        match gpu.readback_pixels(&mut pixels) {
            Ok(()) => stats.push(frame_stats(&pixels)),
            Err(GpuError::NotReady) => {}
            Err(e) => panic!("readback failed: {e}"),
        }
        gpu.advance_readback_cycle();
    }
    stats
}

fn load_preset_with_append(append: &str) -> String {
    let mut src = std::fs::read_to_string(PRESET_PATH).expect("preset reads");
    src.push_str(append);
    src
}

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::default(),
        display: None,
    });
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .ok()?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    Some((device, queue))
}

/// Stage dump: replicate gpu.rs's non-transition graph path by hand on the
/// V1 forced-donut variant and histogram EVERY intermediate texture — the
/// final target, the graph's feedback A/B textures, and blur1/2/3. The first
/// all-black texture in the chain localizes the bug.
#[test]
#[ignore = "requires GPU and local preset pack"]
fn milkdrop2077_stage_dump_v1() {
    use t_viz::renderer::texture::copy_texture_to_readback_buffer;
    use t_viz::renderer::texture::{create_readback_buffer, create_render_texture};
    use t_viz::shaders::load_shader_as_effect;
    use t_viz::vis::dynamic_effect::DynamicEffect;
    use t_viz::vis::effect_trait::VisualEffect;

    let (dev, q) = match device() {
        Some(x) => x,
        None => {
            eprintln!("SKIPPED stage dump: no GPU");
            return;
        }
    };
    if !std::path::Path::new(PRESET_PATH).exists() {
        eprintln!("SKIPPED stage dump: no preset");
        return;
    }

    let (w, h) = (480u32, 320u32);
    let config = render_config(w, h);
    // Reference: T_VIZ_DUMP_CONTROL=1 swaps in control-blob, whose centered
    // donut is guaranteed drawn — its center-box stats calibrate what "donut
    // present" looks like in the dump.
    let dump_src = match std::env::var("T_VIZ_DUMP_VARIANT").as_deref() {
        Ok("green") => load_preset_with_append(
            "\nshape_3_per_frame22=a = 1.0;\nshape_3_per_frame23=x = 0.5;\nshape_3_per_frame24=y = 0.5;\nshape_3_per_frame25=rad = 0.4;\nshape_3_per_frame26=r = 0.0; g = 1.0; b = 0.0;\nshape_3_per_frame27=r2 = 0.0; g2 = 1.0; b2 = 0.0; a2 = 1.0;\n",
        ),
        Ok("greenr") => load_preset_with_append("")
            .replace(
                "shape_3_per_frame1=a = above(q4,1000 - 9000/fps) && above(q3, 1.26);",
                "shape_3_per_frame1=a = 1.0;",
            )
            .replace(
                "shape_3_per_frame8=rad = radi;",
                "shape_3_per_frame8=rad = 0.4;",
            )
            .replace(
                "shape_3_per_frame10=x = xx;",
                "shape_3_per_frame10=x = 0.5;",
            )
            .replace(
                "shape_3_per_frame11=y = yy;",
                "shape_3_per_frame11=y = 0.5;",
            )
            .replace(
                "shape_3_per_frame14=r = 0.5 + 0.5*sin(q1*1.22) + 0.1;",
                "shape_3_per_frame14=r = 0.0;",
            )
            .replace(
                "shape_3_per_frame15=g = 0.45 + 0.45*sin(q1*1.307);",
                "shape_3_per_frame15=g = 1.0;",
            )
            .replace(
                "shape_3_per_frame16=b = 0.45 + 0.45*sin(q1*1.959);",
                "shape_3_per_frame16=b = 0.0;",
            )
            .replace(
                "shape_3_per_frame19=r2 = 0.5 + 0.5*sin(q1*1.622) + 0.1;",
                "shape_3_per_frame19=r2 = 0.0;",
            )
            .replace(
                "shape_3_per_frame20=g2 = 0.45 + 0.45*sin(q1*1.507);",
                "shape_3_per_frame20=g2 = 1.0;",
            )
            .replace(
                "shape_3_per_frame21=b2 = 0.45 + 0.45*sin(q1*1.6559);",
                "shape_3_per_frame21=b2 = 0.0;",
            ),
        Ok("control") => CONTROL_BLOB.to_string(),
        Ok("two") => CONTROL_TWO.to_string(),
        _ => load_preset_with_append(
            "\nshape_3_per_frame22=a = 1.0;\nshape_3_per_frame23=x = 0.5;\nshape_3_per_frame24=y = 0.5;\nshape_3_per_frame25=rad = 0.4;\n",
        ),
    };
    let dir = std::env::temp_dir().join("t-viz-blackframe-diag");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("stage_dump_v1.milk");
    std::fs::write(&path, &dump_src).unwrap();

    let mut source = read_shader_source(&path).unwrap();
    let mut effect = load_shader_as_effect(&mut source, &dev, &config).expect("compile+init");
    if std::env::var("T_VIZ_DUMP_WGSL").is_ok() {
        std::fs::create_dir_all("/tmp/opencode").ok();
        if let Some(comp) = &source.cached_comp_wgsl {
            std::fs::write("/tmp/opencode/comp_v1.wgsl", comp).unwrap();
        } else {
            eprintln!("no cached_comp_wgsl on source after load");
        }
        if let Some(warp) = &source.cached_warp_wgsl {
            std::fs::write("/tmp/opencode/warp_v1.wgsl", warp).unwrap();
        }
        if let Some(geom) = &source.cached_geometry_wgsl {
            std::fs::write("/tmp/opencode/geom_v1.wgsl", geom).unwrap();
        } else {
            eprintln!("no cached_geometry_wgsl on source after load");
        }
        if let Some(pf) = &source.cached_per_frame_wgsl {
            std::fs::write("/tmp/opencode/perframe_v1.wgsl", pf).unwrap();
        } else {
            eprintln!("no cached_per_frame_wgsl on source after load");
        }
    }
    let DynamicEffect::MilkDrop(milk) = &mut effect else {
        panic!("expected MilkDrop variant");
    };

    let render_target = create_render_texture(&dev, &config);
    let intermediate_target = create_render_texture(&dev, &config);
    let audio_texture = t_viz::renderer::texture::create_audio_texture(&dev);

    let _pixels = vec![0u8; (w * h * 4) as usize];
    let (mut bass_att, mut mid_att, mut treble_att) = (0.5f32, 0.5f32, 0.5f32);

    for frame in 0..120 {
        let features = pulse_features(frame, &mut bass_att, &mut mid_att, &mut treble_att);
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

        if frame != 110 {
            continue;
        }

        // Dump: final + graph feedback A/B + blur chain.
        let graph = milk.render_graph();
        let mut dumps: Vec<(String, wgpu::Texture, u32, u32)> =
            vec![("final".into(), render_target.texture.clone(), w, h)];
        if let Some((ta, tb)) = graph.feedback_textures.get("feedback") {
            dumps.push(("feedback A".into(), ta.clone(), w, h));
            dumps.push(("feedback B".into(), tb.clone(), w, h));
        } else {
            eprintln!("  no graph feedback texture named 'feedback'!");
        }
        for (i, bt) in milk.blur_textures().iter().enumerate() {
            if let Some((tex, _)) = bt {
                let (bw, bh) = t_viz::renderer::texture::projectm_blur_sizes(w, h)[i];
                dumps.push((format!("blur{}", i + 1), tex.clone(), bw, bh));
            }
        }

        for (name, tex, tw, th) in dumps {
            let (buf, padded) = create_readback_buffer(&dev, tw, th);
            let (unpadded, _) = t_viz::renderer::texture::padded_bytes_per_row(tw, 4);
            let mut enc =
                dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            copy_texture_to_readback_buffer(&mut enc, &tex, &buf, tw, th, padded);
            q.submit(std::iter::once(enc.finish()));
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());
            buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());
            let view = buf.slice(..).get_mapped_range().expect("map");
            let mut active = 0usize;
            let mut maxc = 0u8;
            let total = (tw * th) as usize;
            // Center-box stats (w/3..2w/3 × h/3..2h/3): a centered rad=0.4
            // donut must light this region brightly; warp-noise trails won't.
            let (cx0, cx1) = (tw / 3, tw * 2 / 3);
            let (cy0, cy1) = (th / 3, th * 2 / 3);
            let mut c_active = 0usize;
            let mut c_max = 0u8;
            let mut green_dom = 0usize;
            let mut red_dom = 0usize;
            let c_total = ((cx1 - cx0) * (cy1 - cy0)) as usize;
            for y in 0..th as usize {
                for x in 0..tw as usize {
                    let i = y * padded as usize + x * 4;
                    let m = view[i].max(view[i + 1]).max(view[i + 2]);
                    if m > 20 {
                        active += 1;
                    }
                    maxc = maxc.max(m);
                    let (vr, vg, vb) = (view[i] as u16, view[i + 1] as u16, view[i + 2] as u16);
                    if vg > vr + 20 && vg > vb + 20 && vg > 100 {
                        green_dom += 1;
                    }
                    if vr > vg + 20 && vr > vb + 20 && vr > 100 {
                        red_dom += 1;
                    }
                    if x >= cx0 as usize
                        && x < cx1 as usize
                        && y >= cy0 as usize
                        && y < cy1 as usize
                    {
                        if m > 20 {
                            c_active += 1;
                        }
                        c_max = c_max.max(m);
                    }
                }
            }
            // Center pixel RGB (post-sRGB-decode readback): identifies the
            // donut's actual channel order in the feedback.
            let (cpx, cpy) = (tw / 2, th / 2);
            let ci = cpy as usize * padded as usize + cpx as usize * 4;
            let (cr, cg, cb) = (view[ci], view[ci + 1], view[ci + 2]);
            drop(view);
            buf.unmap();
            let _ = unpadded;
            eprintln!(
                "  {name:<12} active%={:>6.2} max={maxc} | center active%={:>6.2} center max={c_max} | center rgb=({cr},{cg},{cb}) | green%={:>5.2} red%={:>5.2}",
                active as f32 * 100.0 / total as f32,
                c_active as f32 * 100.0 / c_total as f32,
                green_dom as f32 * 100.0 / total as f32,
                red_dom as f32 * 100.0 / total as f32,
            );
        }

        // Geometry plan (binding 30) + vertex stream (binding 29) readback.
        eprintln!(
            "  geometry_gpu_authoritative={}",
            milk.geometry_gpu_authoritative()
        );
        if let Some((vbuf, pbuf)) = milk.geometry_debug_buffers() {
            let plan_u32s = 1 + 8 * 4;
            let pstage = dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("diag plan stage"),
                size: (plan_u32s * 4) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let stream_f32s = 4096usize;
            let vstage = dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("diag stream stage"),
                size: (stream_f32s * 4) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut enc =
                dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            enc.copy_buffer_to_buffer(&pbuf, 0, &pstage, 0, (plan_u32s * 4) as u64);
            enc.copy_buffer_to_buffer(&vbuf, 0, &vstage, 0, (stream_f32s * 4) as u64);
            q.submit(std::iter::once(enc.finish()));
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());

            pstage.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            let _ = dev.poll(wgpu::PollType::wait_indefinitely());
            {
                let view = pstage.slice(..).get_mapped_range().expect("map plan");
                let plan: Vec<u32> = bytemuck::cast_slice(&view).to_vec();
                let n = (plan[0] as usize).min(8);
                eprintln!("  plan entries={}", plan[0]);
                for e in 0..n {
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
                let floats: Vec<f32> = bytemuck::cast_slice(&view).to_vec();
                let verts = stream_f32s / 8;
                eprintln!("  stream (first {verts} verts, [x,y,r,g,b,a,u,v]):");
                for v in [
                    0usize, 1, 32, 95, 96, 161, 162, 163, 200, 257, 258, 323, 324,
                ] {
                    if v < verts {
                        let b = v * 8;
                        eprintln!(
                            "    v{v:<4} pos=({:+.3},{:+.3}) rgba=({:+.2},{:+.2},{:+.2},{:+.2})",
                            floats[b],
                            floats[b + 1],
                            floats[b + 2],
                            floats[b + 3],
                            floats[b + 4],
                            floats[b + 5],
                        );
                    }
                }
            }
            vstage.unmap();

            for (i, dc) in milk
                .geometry_draw_calls_snapshot()
                .iter()
                .enumerate()
                .take(8)
            {
                eprintln!(
                    "  draw[{i}] {} off={} count={}",
                    dc.pipeline_type, dc.vertex_offset, dc.vertex_count
                );
            }
        } else {
            eprintln!("  no geometry debug buffers (GPU compute inactive?)");
        }
    }
}

/// Comp-shader binding probe: same preset body (bright donut via V1 append)
/// but with the composite replaced by single-term visualizers. Whichever term
/// comes back black identifies the broken composite binding.
#[test]
#[ignore = "requires GPU and local preset pack"]
fn milkdrop2077_comp_binding_probe() {
    if std::env::var("T_VIZ_PROBE").is_err() {
        return; // opt-in: needs GPU + pack
    }
    if !std::path::Path::new(PRESET_PATH).exists() {
        eprintln!("SKIPPED probe: no preset");
        return;
    }
    let Some((dev, q)) = device() else {
        eprintln!("SKIPPED probe: no GPU");
        return;
    };
    use t_viz::vis::dynamic_effect::DynamicEffect;
    use t_viz::vis::effect_trait::VisualEffect;

    let base = load_preset_with_append(
        "\nshape_3_per_frame22=a = 1.0;\nshape_3_per_frame23=x = 0.5;\nshape_3_per_frame24=y = 0.5;\nshape_3_per_frame25=rad = 0.4;\n",
    );
    let green_base = load_preset_with_append(
        "\nshape_3_per_frame22=a = 1.0;\nshape_3_per_frame23=x = 0.5;\nshape_3_per_frame24=y = 0.5;\nshape_3_per_frame25=rad = 0.4;\nshape_3_per_frame26=r = 0.0; g = 1.0; b = 0.0;\nshape_3_per_frame27=r2 = 0.0; g2 = 1.0; b2 = 0.0; a2 = 1.0;\n",
    );
    // V1c: same intent as green_base but by REPLACING the original fragment
    // lines in place (no new fragment numbers). If V1c turns the donut green
    // while green_base doesn't, appended fragments never reach the program.
    let green_replace = load_preset_with_append("")
        .replace(
            "shape_3_per_frame1=a = above(q4,1000 - 9000/fps) && above(q3, 1.26);",
            "shape_3_per_frame1=a = 1.0;",
        )
        .replace(
            "shape_3_per_frame8=rad = radi;",
            "shape_3_per_frame8=rad = 0.4;",
        )
        .replace(
            "shape_3_per_frame10=x = xx;",
            "shape_3_per_frame10=x = 0.5;",
        )
        .replace(
            "shape_3_per_frame11=y = yy;",
            "shape_3_per_frame11=y = 0.5;",
        )
        .replace(
            "shape_3_per_frame14=r = 0.5 + 0.5*sin(q1*1.22) + 0.1;",
            "shape_3_per_frame14=r = 0.0;",
        )
        .replace(
            "shape_3_per_frame15=g = 0.45 + 0.45*sin(q1*1.307);",
            "shape_3_per_frame15=g = 1.0;",
        )
        .replace(
            "shape_3_per_frame16=b = 0.45 + 0.45*sin(q1*1.959);",
            "shape_3_per_frame16=b = 0.0;",
        )
        .replace(
            "shape_3_per_frame19=r2 = 0.5 + 0.5*sin(q1*1.622) + 0.1;",
            "shape_3_per_frame19=r2 = 0.0;",
        )
        .replace(
            "shape_3_per_frame20=g2 = 0.45 + 0.45*sin(q1*1.507);",
            "shape_3_per_frame20=g2 = 1.0;",
        )
        .replace(
            "shape_3_per_frame21=b2 = 0.45 + 0.45*sin(q1*1.6559);",
            "shape_3_per_frame21=b2 = 0.0;",
        );
    let strip_comp = |src: &str| {
        src.lines()
            .filter(|l| !l.starts_with("comp_"))
            .fold(String::new(), |mut acc, l| {
                acc.push_str(l);
                acc.push('\n');
                acc
            })
    };
    let _base_no_comp = strip_comp(&base);
    let green_no_comp = strip_comp(&green_base);

    // Mid-chain probes on the GREEN base: each reproduces the emitted
    // composite up to a stage, then dumps `ret`. The first black probe marks
    // the stage that kills the signal.
    let stage_chain = "\
comp_1=`float2 uv2; float2 d, d_uv; float3 dx, dy;
comp_2=`ret = 3*GetBlur3(uv);
comp_3=`uv2 = uv;
comp_4=`uv *= (0.875-.06*cos(2*(ret.xx+ret.yy)));
comp_5=`uv += .03*cos(2*(ret.xx+ret.yy))+.075;
comp_6=`d = texsize.zw*4;
comp_7=`d_uv = uv;
comp_8=`dx = GetBlur1(d_uv + float2(1,0)*d) - GetBlur1(d_uv - float2(1,0)*d);
comp_9=`dy = GetBlur1(d_uv + float2(0,1)*d) - GetBlur1(d_uv - float2(0,1)*d);
comp_10=`d_uv += float2(dx.x,dy.x)*0.03;
comp_11=`ret = lerp(GetBlur2(d_uv),GetPixel(d_uv),0.4);
";
    let probes: Vec<(&str, String)> = vec![
        (
            "G blur2(uv)",
            format!("{green_no_comp}comp_1=`shader_body {{ ret = GetBlur2(uv).xyz; }}\n"),
        ),
        (
            "G chain->blur2",
            format!("{green_no_comp}{stage_chain}comp_12=`shader_body {{ }}\n"),
        ),
        (
            "G chain->L71",
            format!(
                "{green_no_comp}{stage_chain}comp_12=`ret = (ret.y-ret.x*0.57)*lerp(float3(2,1.2,1.7),1,ret.x)*1.3;\ncomp_13=`shader_body {{ }}\n"
            ),
        ),
        (
            "G chain->L73",
            format!(
                "{green_no_comp}{stage_chain}comp_12=`ret = (ret.y-ret.x*0.57)*lerp(float3(2,1.2,1.7),1,ret.x)*1.3;\ncomp_13=`ret = lerp(ret,0,GetBlur1(d_uv-float2(1,1)*texsize.zw*32).z*0.6);\ncomp_14=`ret = lerp(ret,2,GetPixel(uv2).z*0.26);\ncomp_15=`shader_body {{ }}\n"
            ),
        ),
        (
            "G chain->L74",
            format!(
                "{green_no_comp}{stage_chain}comp_12=`ret = (ret.y-ret.x*0.57)*lerp(float3(2,1.2,1.7),1,ret.x)*1.3;\ncomp_13=`ret = lerp(ret,0,GetBlur1(d_uv-float2(1,1)*texsize.zw*32).z*0.6);\ncomp_14=`ret = lerp(ret,2,GetPixel(uv2).z*0.26);\ncomp_15=`ret *= ret+0.5;\ncomp_16=`shader_body {{ }}\n"
            ),
        ),
        (
            "G full",
            format!(
                "{green_no_comp}{stage_chain}comp_12=`ret = (ret.y-ret.x*0.57)*lerp(float3(2,1.2,1.7),1,ret.x)*1.3;\ncomp_13=`ret = lerp(ret,0,GetBlur1(d_uv-float2(1,1)*texsize.zw*32).z*0.6);\ncomp_14=`ret = lerp(ret,2,GetPixel(uv2).z*0.26);\ncomp_15=`ret *= ret+0.5;\ncomp_16=`ret -= float3(2.6,2.3,2.8);\ncomp_17=`ret = ret*(1-ret)*4;\ncomp_18=`shader_body {{ }}\n"
            ),
        ),
        (
            "V1c blur2(uv)",
            format!(
                "{}comp_1=`shader_body {{ ret = GetBlur2(uv).xyz; }}\n",
                strip_comp(&green_replace)
            ),
        ),
        (
            "V1c chain->L71",
            format!(
                "{}{stage_chain}comp_12=`ret = (ret.y-ret.x*0.57)*lerp(float3(2,1.2,1.7),1,ret.x)*1.3;\ncomp_13=`shader_body {{ }}\n",
                strip_comp(&green_replace)
            ),
        ),
        (
            "V1c full",
            format!(
                "{}{stage_chain}comp_12=`ret = (ret.y-ret.x*0.57)*lerp(float3(2,1.2,1.7),1,ret.x)*1.3;\ncomp_13=`ret = lerp(ret,0,GetBlur1(d_uv-float2(1,1)*texsize.zw*32).z*0.6);\ncomp_14=`ret = lerp(ret,2,GetPixel(uv2).z*0.26);\ncomp_15=`ret *= ret+0.5;\ncomp_16=`ret -= float3(2.6,2.3,2.8);\ncomp_17=`ret = ret*(1-ret)*4;\ncomp_18=`shader_body {{ }}\n",
                strip_comp(&green_replace)
            ),
        ),
        (
            "G full-minus-solarize",
            format!(
                "{green_no_comp}{stage_chain}comp_12=`ret = (ret.y-ret.x*0.57)*lerp(float3(2,1.2,1.7),1,ret.x)*1.3;\ncomp_13=`ret = lerp(ret,0,GetBlur1(d_uv-float2(1,1)*texsize.zw*32).z*0.6);\ncomp_14=`ret = lerp(ret,2,GetPixel(uv2).z*0.26);\ncomp_15=`ret *= ret+0.5;\ncomp_16=`ret -= float3(2.6,2.3,2.8);\ncomp_17=`shader_body {{ }}\n"
            ),
        ),
        (
            "G solarize-only",
            // 0.5 through x*(1-x)*4 = 1.0 → white if the line transpiles;
            // black means the solarize statement breaks composition.
            format!(
                "{green_no_comp}comp_1=`shader_body {{ ret = float3(0.5, 0.5, 0.5); ret = ret*(1-ret)*4; }}\n"
            ),
        ),
        (
            "G subtract-only",
            format!(
                "{green_no_comp}comp_1=`shader_body {{ ret = float3(3.2, 3.2, 3.2); ret -= float3(2.6, 2.3, 2.8); }}\n"
            ),
        ),
        (
            "G base-only",
            format!(
                "{green_no_comp}{stage_chain}comp_12=`ret = vec3(ret.y - ret.x*0.57);\ncomp_13=`shader_body {{ }}\n"
            ),
        ),
        (
            "G mixfactor-only",
            format!(
                "{green_no_comp}{stage_chain}comp_12=`ret = vec3(ret.y - ret.x*0.57)*mix(float3(2,1.2,1.7),1,ret.x);\ncomp_13=`shader_body {{ }}\n"
            ),
        ),
        (
            "G d_uv-view",
            format!(
                "{green_no_comp}{stage_chain}comp_12=`ret = GetPixel(d_uv).xyz;\ncomp_13=`shader_body {{ }}\n"
            ),
        ),
        (
            "G blur1-offset-view",
            format!(
                "{green_no_comp}{stage_chain}comp_12=`ret = GetBlur1(d_uv-float2(1,1)*texsize.zw*32).xyz;\ncomp_13=`shader_body {{ }}\n"
            ),
        ),
    ];

    for (label, src) in probes {
        let dir = std::env::temp_dir().join("t-viz-blackframe-diag");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("probe_{}.milk", label.replace(['(', ')'], "")));
        std::fs::write(&path, &src).unwrap();

        let (w, h) = (480u32, 320u32);
        let config = render_config(w, h);
        let mut source = read_shader_source(&path).unwrap();
        let mut effect = load_shader_as_effect(&mut source, &dev, &config).expect("probe compiles");
        let DynamicEffect::MilkDrop(milk) = &mut effect else {
            panic!("expected MilkDrop variant");
        };
        let render_target = t_viz::renderer::texture::create_render_texture(&dev, &config);
        let intermediate_target = t_viz::renderer::texture::create_render_texture(&dev, &config);
        let audio_texture = t_viz::renderer::texture::create_audio_texture(&dev);
        let _pixels = vec![0u8; (w * h * 4) as usize];
        let (mut ba, mut ma, mut ta) = (0.5f32, 0.5f32, 0.5f32);
        let mut last_active = 0.0f32;
        let mut last_green = 0.0f32;
        let mut last_red = 0.0f32;
        for frame in 0..90 {
            let features = pulse_features(frame, &mut ba, &mut ma, &mut ta);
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
            if frame == 89 {
                let (buf, padded) = t_viz::renderer::texture::create_readback_buffer(&dev, w, h);
                let mut enc =
                    dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
                t_viz::renderer::texture::copy_texture_to_readback_buffer(
                    &mut enc,
                    &render_target.texture,
                    &buf,
                    w,
                    h,
                    padded,
                );
                q.submit(std::iter::once(enc.finish()));
                let _ = dev.poll(wgpu::PollType::wait_indefinitely());
                buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
                let _ = dev.poll(wgpu::PollType::wait_indefinitely());
                let view = buf.slice(..).get_mapped_range().expect("map");
                let mut active = 0usize;
                let mut green_dom = 0usize;
                let mut red_dom = 0usize;
                let total = (w * h) as usize;
                for px in 0..total {
                    let i = (px / w as usize) * padded as usize + (px % w as usize) * 4;
                    let (vr, vg, vb) = (view[i] as u16, view[i + 1] as u16, view[i + 2] as u16);
                    let m = vr.max(vg).max(vb);
                    if m > 20 {
                        active += 1;
                    }
                    if vg > vr + 20 && vg > vb + 20 && vg > 100 {
                        green_dom += 1;
                    }
                    if vr > vg + 20 && vr > vb + 20 && vr > 100 {
                        red_dom += 1;
                    }
                }
                drop(view);
                buf.unmap();
                last_active = active as f32 * 100.0 / total as f32;
                last_green = green_dom as f32 * 100.0 / total as f32;
                last_red = red_dom as f32 * 100.0 / total as f32;
            }
        }
        eprintln!(
            "  probe {label:<26} active%={last_active:>6.2} green%={last_green:>6.2} red%={last_red:>6.2}"
        );
    }
}

#[test]
#[ignore = "requires GPU and local preset pack"]
fn milkdrop2077_resolution_histogram() {
    if !std::path::Path::new(PRESET_PATH).exists() {
        eprintln!("SKIPPED: preset pack not found at {PRESET_PATH}");
        return;
    }
    // Probe for a GPU adapter before creating renderers.
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::default(),
        display: None,
    });
    if pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .is_err()
    {
        eprintln!("SKIPPED milkdrop2077_resolution_histogram: no GPU adapter");
        return;
    }

    // (label, preset, width, height) — t-viz scale sizing for a 120x40
    // terminal plus the g-viz reference resolution. Controls first: they must
    // be non-black at every size, otherwise the harness (not the preset) is
    // the problem.
    // Bisect variants: V1 forces shape_3 (the "donut") visible with a static
    // transform — exercises geometry + blur + composite WITHOUT the per-frame
    // q-math. V2 forces q3/q4 into the open-gate range every frame — the full
    // chain minus the beat detector. If V1 is black, the comp/warp chain is
    // the problem; if V1 shows and the full preset doesn't, the q3/q4 math is.
    let v1 = load_preset_with_append(
        "\nshape_3_per_frame22=a = 1.0;\nshape_3_per_frame23=x = 0.5;\nshape_3_per_frame24=y = 0.5;\nshape_3_per_frame25=rad = 0.4;\n",
    );
    // V1b: like V1 but with colors forced to pure green — the one color that
    // provably passes the composite's solarize window (r=0,g=1,b=0 → g-channel
    // output 0.33). If V1b shows the donut and V1 doesn't, the black frames
    // are the solarize color-window rejecting the sin-animated donut colors.
    let v1b = load_preset_with_append(
        "\nshape_3_per_frame22=a = 1.0;\nshape_3_per_frame23=x = 0.5;\nshape_3_per_frame24=y = 0.5;\nshape_3_per_frame25=rad = 0.4;\nshape_3_per_frame26=r = 0.0; g = 1.0; b = 0.0;\nshape_3_per_frame27=r2 = 0.0; g2 = 1.0; b2 = 0.0; a2 = 1.0;\n",
    );
    // V1c: V1 geometry + q4-gated a2 forced open, ORIGINAL sin colors. If
    // V1c flashes colorfully while V1 stays black, the V1 black is purely
    // the transparent ring (a2 = above(q4-gated) = 0 under a starved beat
    // detector), not the solarize hue window.
    let v1c = load_preset_with_append(
        "\nshape_3_per_frame22=a = 1.0;\nshape_3_per_frame23=x = 0.5;\nshape_3_per_frame24=y = 0.5;\nshape_3_per_frame25=rad = 0.4;\nshape_3_per_frame26=a2 = 1.0;\n",
    );
    // V1d: like V1c but q1 sweeps slowly (bypasses the vol_-explosion hue
    // flicker) so every hue phase gets screen time. If the chain is healthy,
    // flashes should be rich and multicolored like the pm captures.
    let v1d = load_preset_with_append(
        "\nshape_3_per_frame22=a = 1.0;\nshape_3_per_frame23=x = 0.5;\nshape_3_per_frame24=y = 0.5;\nshape_3_per_frame25=rad = 0.35;\nshape_3_per_frame26=a2 = 1.0;\nper_frame_300=q1 = 20.0 + time*2.0;\n",
    );
    let v2 = load_preset_with_append("\nper_frame_300=q3 = 5.0;\nper_frame_301=q4 = 990.0;\n");
    let cases: Vec<(&str, Option<String>, u32, u32)> = vec![
        ("control-red 120x80", Some(CONTROL_RED.to_string()), 120, 80),
        (
            "control-red 1280x720",
            Some(CONTROL_RED.to_string()),
            1280,
            720,
        ),
        (
            "control-blob 120x80",
            Some(CONTROL_BLOB.to_string()),
            120,
            80,
        ),
        (
            "control-blob 1280x720",
            Some(CONTROL_BLOB.to_string()),
            1280,
            720,
        ),
        (
            "milk2077 V1 forced-donut 480x320",
            Some(v1.clone()),
            480,
            320,
        ),
        ("milk2077 V1 forced-donut 120x80", Some(v1), 120, 80),
        ("milk2077 V1b green-donut 480x320", Some(v1b), 480, 320),
        ("milk2077 V1c a2-open 480x320", Some(v1c.clone()), 480, 320),
        ("milk2077 V1c a2-open 1280x720", Some(v1c), 1280, 720),
        (
            "milk2077 V1d hue-sweep 480x320",
            Some(v1d.clone()),
            480,
            320,
        ),
        ("milk2077 V1d hue-sweep 1280x720", Some(v1d), 1280, 720),
        ("milk2077 V2 forced-q 480x320", Some(v2.clone()), 480, 320),
        ("milk2077 V2 forced-q 1280x720", Some(v2), 1280, 720),
        ("milk2077 scale 1 (120x80)", None, 120, 80),
        ("milk2077 scale 4 (480x320)", None, 480, 320),
        ("milk2077 g-viz ref (1280x720)", None, 1280, 720),
    ];

    for (label, preset, w, h) in cases {
        let stats = run_resolution_preset(preset.as_deref(), w, h);
        let frames_active = stats.iter().filter(|s| s.active_pct > 0.5).count();
        let peak_active = stats.iter().map(|s| s.active_pct).fold(0.0f32, f32::max);
        let peak_bright = stats.iter().map(|s| s.bright_pct).fold(0.0f32, f32::max);
        let last = stats.last().copied().unwrap_or(FrameStats {
            active_pct: 0.0,
            bright_pct: 0.0,
            max_channel: 0,
        });
        eprintln!(
            "{label}: readbacks={}/{} frames(active>0.5%)={frames_active} peak_active%={peak_active:.2} peak_bright%={peak_bright:.2} last(active%={:.2} max={})",
            stats.len(),
            FRAMES,
            last.active_pct,
            last.max_channel
        );
        for (i, s) in stats.iter().enumerate().step_by(15) {
            eprintln!(
                "  f{:>3}: active%={:>6.2} bright%={:>5.2} max={}",
                i, s.active_pct, s.bright_pct, s.max_channel
            );
        }
    }
}
