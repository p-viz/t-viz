//! P1 golden-diff: MilkDrop per-frame equations computed on the GPU
//! (`render_milkdrop_per_frame_wgsl` + one `cs_main` dispatch per frame) must
//! match the migrated CPU [`MathEngine`] over the Q block
//! (`array<f32, 44>`, contract binding 25).
//!
//! The fixture also carries `per_vertex_*` equations, which the GPU module
//! evaluates at the representative center vertex after the per-frame
//! results are stored — matching the CPU engine's `generate_warp_mesh`
//! propagation of the nine warp params into context. The CPU reference
//! therefore runs `run_per_frame` + `generate_warp_mesh` before each
//! snapshot.
//!
//! Scope notes: the fixture EXERCISES `rand()` — CPU and GPU draw from the
//! same PCG (`nseel2::PcgRand`) seeded identically from the zeroed
//! `rand_frame` words (the warm-up step makes the all-zero seed advance).
//! The CPU engine is reseeded before each frame exactly like the module's
//! per-dispatch seeding. It EXERCISES the timeline contract fields —
//! `progress`/`frame` are driven with deterministic host values on both
//! sides (GPU reads `uniforms.progress`/`uniforms.frame`, the CPU engine is
//! primed via `set_progress` + its internal counter). It EXERCISES real
//! bounded loops — a parser-form `loop()` accumulating megabuf draws and a
//! `while()` with a per-iteration body — and persistent user variables via
//! binding 34 (`perst` accumulates across frames on BOTH paths; `j8`
//! shares a slot between the program and its reset). Q-vars RESET to their
//! `per_frame_init` values at the start of every frame on BOTH sides
//! (MilkDrop2 semantics; init runs once here and its results are baked into
//! the module via the composer), while megabuf contents persist across
//! frames.

use bytemuck::Zeroable;
use l_viz::EngineAudio;
use l_viz::milkdrop_engine::MathEngine;
use t_viz::renderer::ShaderUniforms;

const W: u32 = 800;
const H: u32 = 600;
const DT: f32 = 1.0 / 60.0;
const FRAMES: usize = 8;

fn fixture() -> (String, String, Option<String>, Vec<(String, f32)>) {
    // Init assigns q's (baked as every-frame resets), a per-frame-
    // accumulated user var (state_init must carry the init value, not zero)
    // and an init-only constant (baked as a literal for per-frame reads).
    let init = "q1 = 0.25; q2 = 1.5; perst = 1.0; myconst = 3.25;";
    let frame = "\
q1 = q1 + bass * 0.1 + 0.02;
q10 = myconst;
zoom = zoom + 0.001 * sin(time * 3);
rot = rot * 0.99 + 0.0005;
megabuf[7] = megabuf[7] + 0.5;\nwarp = if(above(q2, 1.0), warp * 0.98 + megabuf(7) * 0.001, 0.5);
cx = 0.5 + 0.1 * sin(time);
dy = q1 * -0.002;
q3 = rand(1000) * 0.001;
megabuf[11] = megabuf[11] + rand(4);\nq4 = megabuf(11);
q5 = sin(progress * 6.2831853) * 0.05;\nq6 = frame * 0.001;
megabuf[13] = 0;\nloop(4, megabuf[13] = megabuf[13] + rand(5););\nq7 = megabuf(13);
q8 = 0;\nj8 = 0;\nwhile(j8 < 3, j8 = j8 + 1; q8 = q8 + j8 * 0.125;);
perst = perst + 0.25;\nq11 = perst;";
    // Per-vertex: reads rad/ang (center-vertex seeds) and post-per-frame q /
    // warp params; writes back into the propagated set.
    let per_vertex = "\
warp = warp + rad * 0.005 - q3 * 0.001;
zoom = zoom * (1.0 + 0.01 * sin(ang));
dx = dx + q1 * 0.0005;";
    let params = vec![
        ("zoom".to_string(), 1.0f32),
        ("warp".to_string(), 1.0),
        ("rot".to_string(), 0.0),
        ("cx".to_string(), 0.5),
        ("cy".to_string(), 0.5),
        ("dx".to_string(), 0.0),
        ("dy".to_string(), 0.0),
        ("sx".to_string(), 1.0),
        ("sy".to_string(), 1.0),
    ];
    (
        init.to_string(),
        frame.to_string(),
        Some(per_vertex.to_string()),
        params,
    )
}

fn audio() -> EngineAudio {
    EngineAudio {
        bass_rel: 0.6,
        mid_rel: 0.4,
        treble_rel: 0.3,
        bass_att: 0.55,
        mid_att: 0.42,
        treble_att: 0.31,
        ..Default::default()
    }
}

/// CPU reference: run the engine `n` frames (per-frame equations followed by
/// the per-vertex pass via `generate_warp_mesh`, matching MilkDrop order),
/// returning Q after every frame (including the pre-frame initial contents).
fn cpu_reference(n: usize) -> Vec<[f32; 44]> {
    let (init, frame, per_vertex, params) = fixture();
    let init_eqs: Vec<String> = vec![init];
    let frame_eqs: Vec<String> = vec![frame];
    let vertex_eqs: Vec<String> = per_vertex
        .as_ref()
        .map(|src| vec![src.clone()])
        .unwrap_or_default();
    let empty: [Vec<String>; 4] = [vec![], vec![], vec![], vec![]];
    // Seed 0 packs the zeroed rand_frame words the harness uploads; the
    // engine is reseeded before every frame below, mirroring the module's
    // per-dispatch seeding, so both sides draw identical PCG sequences.
    let mut engine = MathEngine::with_rand_seed(
        &init_eqs,
        &frame_eqs,
        &vertex_eqs,
        &empty,
        &empty,
        &empty,
        &empty,
        &empty,
        params.into_iter().collect(),
        0,
    );
    let features = audio();

    let mut out = Vec::with_capacity(n + 1);
    out.push(engine.get_milkdrop_uniforms());
    for k in 0..n {
        engine.reseed_rand(0);
        // Deterministic timeline values, mirrored into the GPU uniforms
        // below (frame k+1 matches the engine's 1-based counter).
        engine.set_progress(((k % 5) as f32) / 5.0);
        engine.run_per_frame(&features, k as f32 * DT, DT, (W, H));
        // Per-vertex propagation lands in the context before the snapshot.
        let _ = engine.generate_warp_mesh(32, 24);
        out.push(engine.get_milkdrop_uniforms());
    }
    out
}

#[test]
#[ignore = "requires a GPU adapter; run explicitly: cargo test --test milkdrop_gpu_per_frame -- --ignored"]
fn gpu_per_frame_matches_cpu_over_q_block() {
    use wgpu::util::DeviceExt;

    let (init_src, frame_src, per_vertex_src, params) = fixture();
    let params_map: std::collections::HashMap<String, f32> = params.into_iter().collect();
    let module = l_viz::compose_milkdrop_per_frame_module(
        &frame_src,
        Some(&init_src),
        &params_map,
        per_vertex_src.as_deref(),
    )
    .expect("per-frame WGSL composition");
    let wgsl = module.wgsl;
    assert!(
        wgsl.contains("@compute @workgroup_size(1)"),
        "expected compute module"
    );
    // The init-computed reset values must be baked as literals.
    assert!(
        wgsl.contains("var q1 = 0.25;") && wgsl.contains("var q2 = 1.5;"),
        "expected per_frame_init Q reset literals"
    );
    // Init-only user vars bake as literals for per-frame reads (0009's
    // bd_maxbpm class); per-frame-accumulated vars take init into state_init.
    assert!(
        wgsl.contains("var myconst = 3.25;"),
        "expected init-only user var baked literal"
    );
    assert!(
        !module.state_vars.contains(&"myconst".to_string()),
        "init-only vars must not consume state slots: {:?}",
        module.state_vars
    );
    let perst_slot = module
        .state_vars
        .iter()
        .position(|v| v == "perst")
        .expect("perst state slot");
    assert!(
        (module.state_init[perst_slot] - 1.0).abs() < 1e-6,
        "perst state_init must carry the init value, got {}",
        module.state_init[perst_slot]
    );
    assert!(
        wgsl.contains("fn _per_vertex_run("),
        "expected folded per-vertex exec"
    );
    // Loops lower to real bounded iteration; `perst` persists via binding 34.
    assert!(wgsl.contains("loop {"), "expected real WGSL loops");
    let has_state = !module.state_vars.is_empty();
    assert_eq!(has_state, wgsl.contains("@binding(34)"));
    assert!(
        !has_state || module.state_vars.contains(&"perst".to_string()),
        "perst must be derived as persistent state: {:?}",
        module.state_vars
    );

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::default(),
        display: None,
    });
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .expect("GPU adapter for golden-diff");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .expect("device for golden-diff");

    // Persistent user-state buffer (binding 34), initialized from the
    // composer's baked values — mirrors the host wiring in milkdrop_effect.
    let state_buf = (!module.state_init.is_empty()).then(|| {
        use wgpu::util::DeviceExt;
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("golden per-frame state"),
            contents: bytemuck::cast_slice(&module.state_init),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        })
    });

    // Warp displacement field buffer (binding 35): present whenever the
    // composed module declares it — i.e. the fixture carries per_vertex
    // equations, so the module fills the field after the center fold.
    let warp_field_buf = wgsl.contains("@binding(35)").then(|| {
        use wgpu::util::DeviceExt;
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("golden warp field"),
            contents: &[0u8; l_viz::milkdrop_engine::motion_vectors::WARP_FIELD_FLOATS * 4][..],
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        })
    });

    let mut bgl_entries = vec![
        wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: 25,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: 27,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: 28,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        },
    ];
    if state_buf.is_some() {
        bgl_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 34,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
    }
    if warp_field_buf.is_some() {
        bgl_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 35,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
    }
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("per-frame golden BGL"),
        entries: &bgl_entries,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("per-frame golden"),
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Owned(wgsl)),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("per-frame golden layout"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("per-frame golden"),
        layout: Some(&pipeline_layout),
        module: &module,
        entry_point: Some("cs_main"),
        compilation_options: Default::default(),
        cache: None,
    });

    // CPU snapshots (index 0 = pre-first-frame initial Q).
    let cpu_frames = cpu_reference(FRAMES);
    let init_q = cpu_frames[0];

    let q_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("golden q"),
        contents: bytemuck::cast_slice(&init_q),
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
    });

    let mut uniforms = ShaderUniforms::zeroed();
    let features = audio();
    uniforms.bass = features.bass_rel;
    uniforms.mid = features.mid_rel;
    uniforms.treble = features.treble_rel;
    uniforms.bass_att = features.bass_att;
    uniforms.mid_att = features.mid_att;
    uniforms.treble_att = features.treble_att;
    uniforms.resolution = [W as f32, H as f32];

    let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("golden uniforms"),
        contents: bytemuck::cast_slice(&[uniforms]),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    // Megabuffer storage, zero-initialized on both sides (CPU engine starts
    // with an empty map; GPU buffers start zeroed). Sized from the same
    // nseel2 constant the CPU engine clamps indices with.
    let mb_size = (l_viz::milkdrop_engine::nseel2::MEGABUF_SLOTS * 4) as u64;
    let gm_size = (l_viz::milkdrop_engine::nseel2::GMEGABUF_TOTAL_SLOTS * 4) as u64;
    let mb_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("golden megabuf"),
        size: mb_size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let gm_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("golden gmegabuf"),
        size: gm_size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let mut bg_entries = vec![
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
    if let Some(ref buf) = state_buf {
        bg_entries.push(wgpu::BindGroupEntry {
            binding: 34,
            resource: buf.as_entire_binding(),
        });
    }
    if let Some(ref buf) = warp_field_buf {
        bg_entries.push(wgpu::BindGroupEntry {
            binding: 35,
            resource: buf.as_entire_binding(),
        });
    }
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("golden bind group"),
        layout: &bgl,
        entries: &bg_entries,
    });

    // Staging snapshots halfway through and at the end.
    let staging_mid = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("golden stage mid"),
        size: 44 * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let staging_end = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("golden stage end"),
        size: 44 * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let half = FRAMES / 2;
    for k in 0..FRAMES {
        uniforms.time = k as f32 * DT;
        uniforms.delta_time = DT;
        // Timeline contract fields — same values the CPU engine is primed
        // with (see cpu_reference).
        uniforms.progress = ((k % 5) as f32) / 5.0;
        uniforms.frame = (k + 1) as u32;
        // Per-frame submission: queue.write_buffer calls made before a
        // single combined submit would all land before the dispatches,
        // leaving every dispatch reading the LAST frame's uniform values.
        queue.write_buffer(&uniform_buf, 0, bytemuck::cast_slice(&[uniforms]));
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        if k + 1 == half || k + 1 == FRAMES {
            let stage = if k + 1 == half {
                &staging_mid
            } else {
                &staging_end
            };
            encoder.copy_buffer_to_buffer(&q_buf, 0, stage, 0, 44 * 4);
        }
        queue.submit(Some(encoder.finish()));
    }

    fn read_back(device: &wgpu::Device, buf: &wgpu::Buffer) -> [f32; 44] {
        let (tx, rx) = std::sync::mpsc::channel();
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).ok();
        rx.recv().unwrap().expect("map staging");
        let bytes: Vec<u8> = slice.get_mapped_range().unwrap().to_vec();
        buf.unmap();
        let mut out = [0f32; 44];
        out.copy_from_slice(bytemuck::cast_slice(&bytes));
        out
    }

    let mid_q = read_back(&device, &staging_mid);
    let end_q = read_back(&device, &staging_end);

    for (k, gpu_q) in [(half - 1, mid_q), (FRAMES - 1, end_q)] {
        let cpu_q = &cpu_frames[k + 1]; // +1 skips initial snapshot
        for i in 0..44 {
            let d = (cpu_q[i] - gpu_q[i]).abs();
            assert!(
                d <= 1e-4,
                "frame {k} slot {i} ({}) diverged: cpu={} gpu={} (abs {d})",
                slot_name(i),
                cpu_q[i],
                gpu_q[i]
            );
        }
    }
}

fn slot_name(i: usize) -> &'static str {
    match i {
        0..=31 => "q",
        32 => "dx",
        33 => "dy",
        34 => "cx",
        35 => "cy",
        36 => "sx",
        37 => "sy",
        38 => "warp",
        39 => "zoom",
        40 => "rot",
        41 => "fVideoEchoZoom",
        42 => "fVideoEchoAlpha",
        _ => "nVideoEchoOrientation",
    }
}
