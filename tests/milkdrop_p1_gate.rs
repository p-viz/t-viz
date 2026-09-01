//! P1 host wiring gate: with `T_VIZ_GPU_PER_FRAME=1`, a MilkDrop preset with
//! per-frame equations must produce an active compute pipeline in the loaded
//! effect; without the flag it must not. Exercises the real
//! `load_shader_as_effect` path (loader → WGSL generation → effect init).

use std::sync::atomic::{AtomicUsize, Ordering};
use t_viz::renderer::RenderConfig;
use t_viz::shaders::load_shader_as_effect;
use t_viz::vis::dynamic_effect::DynamicEffect;

const PRESET: &str = "\
[preset00]
fRating=3.000000
fDecay=0.98
zoom=1.002
per_frame_init_1=q1 = 0.25; q2 = 1.5;
per_frame_1=q1 = q1 + bass * 0.1 + 0.02;
per_frame_2=zoom = zoom + 0.001 * sin(time * 3);
per_frame_3=warp = if(above(q2, 1.0), warp * 0.98, 0.5);
per_vertex_1=warp = warp + rad * 0.001;
per_pixel_1=zoom = zoom + 0.01*sin(rad*8);
warp_1=`shader_body { ret = tex2D(sampler_main, uv).xyz; }
comp_1=`shader_body { ret = tex2D(sampler_main, uv).xyz; }
shapecode_0_enabled=1
shapecode_0_sides=4
shape_0_per_frame1=rad = rad + pulse*0.1;
wavecode_0_enabled=1
wavecode_0_samples=8
wave_0_per_point1=x = value1;
mv_a=0.5
mv_x=2
mv_y=2
";

fn render_config() -> RenderConfig {
    RenderConfig {
        width: 800,
        height: 600,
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

/// The two tests toggle the same process env var; serialize them so parallel
/// test threads can't race the flag between set_var and load.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static FILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

fn load_with_flag(flag: &str, dev: &wgpu::Device) -> Result<DynamicEffect, String> {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: serialized by ENV_LOCK.
    let prev = std::env::var("T_VIZ_GPU_PER_FRAME").ok();
    unsafe { std::env::set_var("T_VIZ_GPU_PER_FRAME", flag) };

    let count = FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join("t-viz-p1-gate");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!(
        "p1_gate_{}_{}_{}.milk",
        std::process::id(),
        flag,
        count
    ));
    std::fs::write(&path, PRESET).unwrap();

    let mut source = t_viz::shaders::read_shader_source(&path)?;
    let result = load_shader_as_effect(&mut source, dev, &render_config());
    let _ = std::fs::remove_file(&path);

    match prev {
        Some(v) => unsafe { std::env::set_var("T_VIZ_GPU_PER_FRAME", v) },
        None => unsafe { std::env::remove_var("T_VIZ_GPU_PER_FRAME") },
    }

    result
}

#[test]
fn p1_compute_pipeline_active_when_flag_on() {
    use t_viz::vis::effect_trait::VisualEffect;

    let Some((dev, q)) = device() else {
        eprintln!("SKIPPED p1_compute_pipeline_active_when_flag_on: no GPU adapter available");
        return;
    };
    let mut effect = load_with_flag("1", &dev).expect("milkdrop preset loads");
    let DynamicEffect::MilkDrop(milk) = &mut effect else {
        panic!("expected MilkDrop effect variant");
    };
    assert!(
        milk.per_frame_compute_active(),
        "flag on: per-frame compute pipeline must be created"
    );
    assert!(
        milk.geometry_compute_active(),
        "flag on: geometry compute pipeline must be created (shape + wave + mv fixture)"
    );
    assert!(
        milk.geometry_gpu_authoritative(),
        "flag on: static-structure fixture must take the fallback-only flip"
    );

    // Smoke: flagged update() frames encode + submit the compute dispatch;
    // a validation error would panic here.
    let features = t_viz::fft::features::AudioFeatures::default();
    for k in 0..5u32 {
        milk.update(&q, &features, k as f32 / 60.0, 1.0 / 60.0, (800, 600));
    }
}

#[test]
fn p1_compute_pipeline_inactive_when_flag_off() {
    let Some((dev, _q)) = device() else {
        eprintln!("SKIPPED p1_compute_pipeline_inactive_when_flag_off: no GPU adapter available");
        return;
    };
    let effect = load_with_flag("0", &dev).expect("milkdrop preset loads");
    let DynamicEffect::MilkDrop(milk) = &effect else {
        panic!("expected MilkDrop effect variant");
    };
    assert!(
        !milk.per_frame_compute_active(),
        "flag off: no compute pipeline expected"
    );
}
