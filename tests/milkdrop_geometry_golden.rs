//! P3 geometry golden-diff: the entire custom-geometry vertex stream
//! (shapes, custom waves, builtin wave, motion vectors) written by the GPU
//! geometry compute pass must match the CPU engine's
//! `evaluate_custom_geometry` output — positions, colors, ordering, and
//! draw boundaries.
//!
//! Fixture exercises: two shapes, multiple instances, cross-frame state
//! (`pulse = pulse + 0.05` accumulation), border + thick outline; one
//! custom wave with cross-frame state (`sw`), baked scaling/smoothing,
//! waveform sampling from the uploaded `wave_data` buffer, and a per-point
//! program mixing `value1/value2/sample` with persistent state; the
//! builtin wave (mode 0 circle over the uploaded stereo waveform); and
//! motion vectors driven by the per-frame-updated warp params in the Q
//! storage.

use t_viz::renderer::RenderConfig;
use t_viz::shaders::load_shader_as_effect;
use t_viz::vis::dynamic_effect::DynamicEffect;

const W: u32 = 800;
const H: u32 = 600;

fn render_config() -> RenderConfig {
    RenderConfig {
        width: W,
        height: H,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: t_viz::renderer::TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    }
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

#[test]
#[ignore = "requires a GPU adapter; run explicitly: cargo test --test milkdrop_geometry_golden -- --ignored"]
fn gpu_shape_vertices_match_cpu() {
    use bytemuck::Zeroable;
    use l_viz::EngineAudio;
    use l_viz::MathEngine;

    let preset_src = "\
[preset00]
fRating=3.000000
fDecay=0.98
shapecode_0_enabled=1
shapecode_0_sides=5
shapecode_0_num_inst=2
shapecode_0_x=0.4
shapecode_0_y=0.3
shapecode_0_rad=0.15
shapecode_0_r=1.0
shapecode_0_g=0.2
shapecode_0_b=0.1
shapecode_0_a=1.0
shapecode_0_border_a=1.0
shapecode_0_thickoutline=1
shapecode_0_textured=1
shapecode_0_tex_zoom=1.3
shapecode_0_tex_ang=0.7
shape_0_init1=pulse = 0.1;
shape_0_per_frame1=pulse = pulse*0.7 + 0.05;
shape_0_per_frame2=rad = rad + pulse*0.2;
per_frame_3=q1 = q1 + 0.01;
per_vertex_1=zoom = zoom + rad * 0.08;
wavecode_0_enabled=1
wavecode_0_samples=16
wavecode_0_scaling=1.5
wavecode_0_smoothing=0.5
wave_0_per_frame1=sw = sw + 0.05;
wave_0_init1=sw = 0.3;
wave_0_per_point1=x = value1;
wave_0_per_point2=y = value2 + sw;
mv_a=0.5
mv_x=3
mv_y=2
shapecode_1_enabled=0
wavecode_1_enabled=0
";

    let dir = std::env::temp_dir().join("t-viz-p3-gate");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("p3_gate.milk");
    std::fs::write(&path, preset_src).unwrap();

    let (dev, _queue) = device().expect("GPU adapter for P3 gate");
    let mut source = t_viz::shaders::read_shader_source(&path).unwrap();
    let effect = load_shader_as_effect(&mut source, &dev, &render_config()).expect("preset loads");
    let DynamicEffect::MilkDrop(milk) = &effect else {
        panic!("expected MilkDrop effect variant");
    };
    assert!(
        milk.geometry_compute_active(),
        "geometry compute pipeline must be created (flag on)"
    );
    let Some(geometry_wgsl) = milk.geometry_wgsl_source() else {
        panic!("geometry WGSL source missing");
    };

    // ── CPU reference: drive the engine directly for N frames ──
    let preset = t_viz::shaders::parse_milk_file(&path).unwrap();
    let mut params = preset.params.clone();
    for (k, v) in &preset.q_vars {
        params.insert(k.clone(), *v);
    }
    // NOTE: shape init equations are passed for real (not `&empty`): the
    // GPU state buffer is seeded from init snapshots, so masking init here
    // would hide init-path divergence. Same for wave init (see the
    // `wave_0_init1` fixture line).
    let mut engine = MathEngine::new(
        &preset.per_frame_init_eqs,
        &preset.per_frame_eqs,
        &preset.per_vertex_eqs,
        &preset.custom_wave_init_eqs,
        &preset.custom_wave_per_frame_eqs,
        &preset.custom_wave_per_point_eqs,
        &preset.custom_shape_init_eqs,
        &preset.custom_shape_per_frame_eqs,
        params.clone(),
    );
    // Geometry state init snapshot while the engine is fresh (post-init
    // context, 0 frames run) — same resolution the production loader uses.
    let mut shape_programs: [Option<String>; 4] = [None, None, None, None];
    for (i, eqs) in preset.custom_shape_per_frame_eqs.iter().enumerate() {
        if !eqs.is_empty() {
            shape_programs[i] = Some(eqs.join("\n"));
        }
    }
    let mut wave_programs: [Option<l_viz::WavePrograms>; 4] = Default::default();
    for (i, slot) in wave_programs.iter_mut().enumerate() {
        let pf = preset.custom_wave_per_frame_eqs[i].join("\n");
        let pp = preset.custom_wave_per_point_eqs[i].join("\n");
        if !pf.is_empty() || !pp.is_empty() {
            *slot = Some(l_viz::WavePrograms {
                per_frame: pf,
                per_point: pp,
            });
        }
    }
    let geo_info = l_viz::render_milkdrop_geometry_wgsl(&shape_programs, &wave_programs, &params)
        .expect("geometry layout");
    let geom_state_init = t_viz::shaders::loader::resolve_geometry_state_init(
        &engine,
        &geo_info.state_layout,
        geo_info.state_slots,
    );
    // Ramped stereo waveform so the smoothing/normalization math is actually
    // exercised (constant input would hide coefficient errors).
    let mut features = EngineAudio::default();
    for i in 0..512 {
        features.waveform_l[i] = 0.5 * (i as f32 / 511.0);
        features.waveform_r[i] = -0.25 * (i as f32 / 511.0);
    }

    const FRAMES: usize = 6;
    let mut cpu_verts: Vec<t_viz::shaders::GeometryVertex> = Vec::new();
    let mut cpu_calls = Vec::new();
    let mut cpu_sources: Vec<l_viz::GeomDrawSource> = Vec::new();
    for k in 0..FRAMES {
        engine.run_per_frame(&features, k as f32 / 60.0, 1.0 / 60.0, (W, H));
        // Evaluate every frame (state persists inside the engine); snapshot
        // only the FINAL frame's geometry, matching the GPU replay.
        cpu_verts.clear();
        cpu_calls.clear();
        cpu_sources.clear();
        engine.evaluate_custom_geometry_with_sources(
            &features,
            &mut cpu_verts,
            &mut cpu_calls,
            &mut cpu_sources,
        );
    }
    assert!(
        cpu_calls
            .iter()
            .any(|c| c.pipeline_type.starts_with("shape_fill")),
        "CPU path produced no shape vertices"
    );
    assert!(
        cpu_sources
            .iter()
            .any(|s| matches!(s, l_viz::GeomDrawSource::Wave(0))),
        "CPU path produced no custom-wave draw"
    );

    // ── Draw plan from the final frame's shape draws ──
    let cpu_field = engine.take_warp_field();
    let mut plan: Vec<u32> = Vec::with_capacity(1 + cpu_calls.len() * 4);
    plan.push(0);
    let num_inst = |slot: usize| -> u32 {
        params
            .get(&format!("shapecode_{slot}_num_inst"))
            .copied()
            .unwrap_or(1.0)
            .clamp(1.0, 1024.0) as u32
    };
    let shape_has_code =
        |slot: usize| -> bool { !preset.custom_shape_per_frame_eqs[slot].is_empty() };
    let active_slots: Vec<usize> = (0..4).filter(|s| shape_has_code(*s)).collect();
    assert!(!active_slots.is_empty(), "fixture needs at least one shape");
    let mut slot_cursor = 0usize;
    let mut inst_cursor = 0u32;
    let mut i = 0;
    while i < cpu_calls.len() {
        if !cpu_calls[i].pipeline_type.starts_with("shape_fill") {
            i += 1;
            continue;
        }
        while inst_cursor >= num_inst(active_slots[slot_cursor]) {
            slot_cursor += 1;
            inst_cursor = 0;
            assert!(slot_cursor < active_slots.len(), "plan ran past slots");
        }
        let base = cpu_calls[i].vertex_offset;
        let mut count = cpu_calls[i].vertex_count;
        let mut j = i + 1;
        while j < cpu_calls.len() && cpu_calls[j].pipeline_type.starts_with("border") {
            count += cpu_calls[j].vertex_count;
            j += 1;
        }
        plan.push(active_slots[slot_cursor] as u32);
        plan.push(inst_cursor);
        plan.push(base);
        plan.push(count);
        plan[0] += 1;
        inst_cursor += 1;
        i = j;
    }
    // Custom-wave entry: slot 4 (wave 0), single instance.
    if let Some((w_idx, _)) = cpu_sources
        .iter()
        .enumerate()
        .find(|(_, s)| matches!(s, l_viz::GeomDrawSource::Wave(0)))
    {
        let dc = &cpu_calls[w_idx];
        plan.push(4);
        plan.push(0);
        plan.push(dc.vertex_offset);
        plan.push(dc.vertex_count);
        plan[0] += 1;
    }
    // Builtin wave (slot 8) + motion vectors (slot 9): one entry per
    // distinct range, deduplicating thick-outline duplicate calls.
    let mut cursor = cpu_calls
        .iter()
        .zip(&cpu_sources)
        .filter(|(_, s)| {
            matches!(
                s,
                l_viz::GeomDrawSource::Shape(_) | l_viz::GeomDrawSource::Wave(_)
            )
        })
        .map(|(c, _)| c.vertex_offset + c.vertex_count)
        .max()
        .unwrap_or(0);
    let mut last: Option<(u32, u32)> = None;
    for (dc, source) in cpu_calls.iter().zip(&cpu_sources) {
        let slot = match source {
            l_viz::GeomDrawSource::BuiltinWave => 8u32,
            l_viz::GeomDrawSource::MotionVectors => 9u32,
            _ => continue,
        };
        let key = (dc.vertex_offset, dc.vertex_count);
        if last != Some(key) {
            plan.push(slot);
            plan.push(0);
            plan.push(dc.vertex_offset);
            plan.push(dc.vertex_count);
            plan[0] += 1;
            cursor = cursor.max(dc.vertex_offset + dc.vertex_count);
            last = Some(key);
        }
    }
    let _ = cursor;

    // Per-frame module for the same equations (init-aware: bakes the Q
    // reset literals exactly like the production loader path). The fixture
    // carries per_vertex equations, so the composed module ALSO fills the
    // warp displacement field (binding 35).
    let pv_src = if preset.per_vertex_eqs.is_empty() {
        None
    } else {
        Some(preset.per_vertex_eqs.join("\n"))
    };
    let pf = l_viz::compose_milkdrop_per_frame_module(
        &preset.per_frame_eqs.join("\n"),
        Some(preset.per_frame_init_eqs.join("\n").as_str()),
        &params,
        pv_src.as_deref(),
    )
    .expect("per-frame WGSL");
    let per_frame_wgsl = pf.wgsl;
    let writes_warp_field = per_frame_wgsl.contains("@binding(35)");

    // ── GPU replay: per-frame Q dispatch + geometry dispatch, N frames ──
    // Two STAGE layouts (like production): the geometry stage is already at
    // the 8-storage-buffer default limit, so binding 35 (the field alias of
    // consts) lives only in the per-frame layout.
    let (gdev, gqueue) = device().expect("second GPU adapter");
    let entry = |binding: u32| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: if binding == 0 {
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            }
        } else {
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            }
        },
        count: None,
    };
    let mut pf_bindings: Vec<u32> = vec![0, 25, 27, 28];
    if !pf.state_vars.is_empty() {
        pf_bindings.push(34);
    }
    if writes_warp_field {
        pf_bindings.push(35);
    }
    let bgl_entries: Vec<wgpu::BindGroupLayoutEntry> =
        pf_bindings.iter().map(|&b| entry(b)).collect();
    let pf_bgl = gdev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("p3 per-frame BGL"),
        entries: &bgl_entries,
    });
    let geo_bindings: Vec<u32> = vec![0, 25, 27, 28, 29, 30, 31, 32, 33];
    let bgl_geo_entries: Vec<wgpu::BindGroupLayoutEntry> =
        geo_bindings.iter().map(|&b| entry(b)).collect();
    let geo_bgl = gdev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("p3 golden BGL"),
        entries: &bgl_geo_entries,
    });

    let pf_module = gdev.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("p3 per-frame"),
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Owned(per_frame_wgsl)),
    });
    let pf_pipeline = gdev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("p3 per-frame"),
        layout: Some(
            &gdev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&pf_bgl)],
                immediate_size: 0,
            }),
        ),
        module: &pf_module,
        entry_point: Some("cs_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let geo_module = gdev.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("p3 geometry"),
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Owned(geometry_wgsl.to_string())),
    });
    let geo_pipeline = gdev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("p3 geometry"),
        layout: Some(
            &gdev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&geo_bgl)],
                immediate_size: 0,
            }),
        ),
        module: &geo_module,
        entry_point: Some("cs_main"),
        compilation_options: Default::default(),
        cache: None,
    });

    let q_buf = gdev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("p3 q"),
        size: 44 * 4,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mb_size = (l_viz::milkdrop_engine::nseel2::MEGABUF_SLOTS * 4) as u64;
    let gm_size = (l_viz::milkdrop_engine::nseel2::GMEGABUF_TOTAL_SLOTS * 4) as u64;
    let mb_buf = gdev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("p3 mb"),
        size: mb_size,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let gm_buf = gdev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("p3 gm"),
        size: gm_size,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let geom_buf = gdev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("p3 geom"),
        size: 65536 * 8 * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let plan_buf = gdev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("p3 plan"),
        size: 65536 * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let consts_buf = gdev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("p3 consts"),
        size: 1600 * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let state_buf = gdev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("p3 state"),
        size: 65536 * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let wave_data_buf = gdev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("p3 wave data"),
        size: 12288 * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let uniform_buf = gdev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("p3 uniforms"),
        size: 512,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    // Geometry-stage bind group (8 storage buffers — at the default limit).
    let geo_bind_group = gdev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("p3 golden BG"),
        layout: &geo_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 25,
                resource: q_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 27,
                resource: mb_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 28,
                resource: gm_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 29,
                resource: geom_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 30,
                resource: plan_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 31,
                resource: consts_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 32,
                resource: state_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 33,
                resource: wave_data_buf.as_entire_binding(),
            },
        ],
    });
    // Per-frame-stage bind group (+34 state, +35 field alias of consts).
    let mut pf_bg_entries: Vec<wgpu::BindGroupEntry> = vec![
        wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform_buf.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 25,
            resource: q_buf.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 27,
            resource: mb_buf.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 28,
            resource: gm_buf.as_entire_binding(),
        },
    ];
    if !pf.state_vars.is_empty() {
        pf_bg_entries.push(wgpu::BindGroupEntry {
            binding: 34,
            resource: state_buf.as_entire_binding(),
        });
    }
    if writes_warp_field {
        pf_bg_entries.push(wgpu::BindGroupEntry {
            binding: 35,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &consts_buf,
                offset: 256,
                size: None,
            }),
        });
    }
    let pf_bind_group = gdev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("p3 per-frame BG"),
        layout: &pf_bgl,
        entries: &pf_bg_entries,
    });

    // The consts block mirrors `MilkDropEffect::write_geometry_consts` with
    // this fixture's defaults (audio rel bands are zero; aspect 800x600).
    let mut consts = [0.0f32; 1600];
    consts[0] = 0.75;
    consts[1] = 1.0;
    consts[2] = 1.0;
    consts[3] = W as f32;
    consts[4] = H as f32;
    consts[5] = 1.0;
    consts[6] = 1.0;
    consts[16] = 0.0; // nwavemode
    consts[17] = 1.0; // wave_r
    consts[18] = 1.0; // wave_g
    consts[19] = 1.0; // wave_b
    consts[20] = 0.5; // wave_x
    consts[21] = 0.5; // wave_y
    consts[22] = 0.8; // wave_a (fwavealpha default)
    consts[23] = 0.0; // mystery
    consts[24] = 1.0; // bmaximizewavecolor
    consts[25] = 1.0; // brighten resolved
    consts[30] = 0.75; // fwavesmoothing (clamped)
    consts[31] = 0.75; // modwavealphastart
    consts[32] = 0.95; // modwavealphaend
    consts[39] = 0.0; // fshader
    consts[40] = 3.0; // mv_x
    consts[41] = 2.0; // mv_y
    consts[42] = 0.9; // mv_l
    consts[43] = 1.0; // mv_r
    consts[44] = 1.0; // mv_g
    consts[45] = 1.0; // mv_b
    consts[46] = 0.5; // mv_a
    // Warp displacement field: validity flag + CPU-built region (the GPU
    // kernel bilinearly samples it for motion-vector trails).
    if !cpu_field.is_empty() {
        consts[49] = 1.0;
        consts[64..64 + cpu_field.len()].copy_from_slice(&cpu_field);
    }
    gqueue.write_buffer(&consts_buf, 0, bytemuck::cast_slice(&consts));
    gqueue.write_buffer(&plan_buf, 0, bytemuck::cast_slice(&plan));
    // Geometry state init (init snapshots, resolved while the engine was
    // fresh) — without this the kernel starts user vars at zero while the
    // CPU starts them at init values.
    gqueue.write_buffer(&state_buf, 0, bytemuck::cast_slice(&geom_state_init));
    // Wave audio upload — same ramp the CPU engine reads.
    let mut wave_data = [0.0f32; 2048];
    wave_data[1024..1536].copy_from_slice(&features.waveform_l);
    wave_data[1536..2048].copy_from_slice(&features.waveform_r);
    gqueue.write_buffer(&wave_data_buf, 0, bytemuck::cast_slice(&wave_data));

    let staging = gdev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("p3 stage"),
        size: 65536 * 8 * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    for k in 0..FRAMES {
        let mut uniforms = t_viz::renderer::ShaderUniforms::zeroed();
        uniforms.time = k as f32 / 60.0;
        uniforms.delta_time = 1.0 / 60.0;
        uniforms.resolution = [W as f32, H as f32];
        gqueue.write_buffer(&uniform_buf, 0, bytemuck::cast_slice(&[uniforms]));
        let mut encoder =
            gdev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&pf_pipeline);
            pass.set_bind_group(0, &pf_bind_group, &[]);
            pass.dispatch_workgroups(1, 1, 1);
            pass.set_pipeline(&geo_pipeline);
            pass.set_bind_group(0, &geo_bind_group, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        if k + 1 == FRAMES {
            encoder.copy_buffer_to_buffer(&geom_buf, 0, &staging, 0, 65536 * 8 * 4);
        }
        gqueue.submit(Some(encoder.finish()));
    }

    let (tx, rx) = std::sync::mpsc::channel();
    staging
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
    gdev.poll(wgpu::PollType::wait_indefinitely()).ok();
    rx.recv().unwrap().unwrap();
    let bytes: Vec<u8> = staging.get_mapped_range(..).unwrap().to_vec();
    staging.unmap();
    let gpu_flat: Vec<f32> = bytemuck::cast_slice(&bytes).to_vec();

    // Compare the ENTIRE GPU-computed stream: shapes, custom waves,
    // builtin wave, and motion vectors.
    let max_vert = cpu_calls
        .iter()
        .zip(&cpu_sources)
        .filter(|(_, s)| {
            matches!(
                s,
                l_viz::GeomDrawSource::Shape(_)
                    | l_viz::GeomDrawSource::Wave(_)
                    | l_viz::GeomDrawSource::BuiltinWave
                    | l_viz::GeomDrawSource::MotionVectors
            )
        })
        .map(|(c, _)| c.vertex_offset + c.vertex_count)
        .max()
        .unwrap_or(0) as usize;
    assert!(max_vert > 0, "no GPU-compared vertices");

    for vi in 0..max_vert {
        let cv = &cpu_verts[vi];
        let comps = [
            cv.position[0],
            cv.position[1],
            cv.color[0],
            cv.color[1],
            cv.color[2],
            cv.color[3],
            cv.uv[0],
            cv.uv[1],
        ];
        for c in 0..8 {
            let gv = gpu_flat[vi * 8 + c];
            assert!(
                (comps[c] - gv).abs() <= 1e-3 + comps[c].abs() * 1e-4,
                "vertex {vi} component {c}: cpu={} gpu={gv}",
                comps[c]
            );
        }
    }
}
