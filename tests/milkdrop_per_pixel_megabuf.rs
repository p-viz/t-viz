//! Regression gate for live per-pixel megabuf reads (RENDER-CONTRACT §12):
//! the per-pixel fragment module must declare contract bindings 27/28 and
//! lower megabuf reads through the shared buffers (not zero-stubs), and a
//! census preset that reads `gmegabuf` in per-pixel code must run the full
//! host path (bind-group completeness) cleanly.
//!
//! The WGSL assertions are CPU-only; the render smoke needs a GPU adapter
//! and the pack checkout, skipping gracefully otherwise.

use std::path::Path;

/// Census preset reading `gmegabuf` in per-pixel code
/// (`zoom = 0.99 + 0.06*abs(pow(gmegabuf(50000+rad*30),1))`).
const PRESET: &str = "../p-viz-preset-pack/milkdrop/martin - polar lights.milk";

#[test]
#[ignore = "requires local preset pack"]
fn per_pixel_megabuf_reads_are_live() {
    let path = Path::new(PRESET);
    if !path.is_file() {
        eprintln!("SKIPPED: preset pack not found at {PRESET}");
        return;
    }
    let src = std::fs::read_to_string(path).expect("preset reads");
    let contract = l_viz::transpile_contract(&src).expect("contract transpiles");
    let per_pixel = contract
        .per_pixel
        .expect("preset defines per_pixel equations");
    assert!(
        per_pixel.contains("@group(0) @binding(27)"),
        "per-pixel must declare the megabuf binding"
    );
    assert!(
        per_pixel.contains("@group(0) @binding(28)"),
        "per-pixel must declare the gmegabuf binding"
    );
    assert!(
        per_pixel.contains("_gm_read("),
        "per-pixel must lower gmegabuf reads through the live helper"
    );
    let module = naga::front::wgsl::parse_str(&per_pixel).expect("per-pixel parses");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .expect("per-pixel validates");
}

#[test]
#[ignore = "requires GPU and local preset pack"]
fn per_pixel_megabuf_preset_renders() {
    use t_viz::renderer::{GpuError, GpuRenderer, RenderConfig, TransitionSpeed};
    use t_viz::shaders::ShaderFormat;
    use t_viz::vis::EffectRegistry;

    let path = Path::new(PRESET);
    if !path.is_file() {
        eprintln!("SKIPPED: preset pack not found at {PRESET}");
        return;
    }
    let config = RenderConfig {
        width: 480,
        height: 320,
        grid_width: 120,
        grid_height: 40,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };
    let mut gpu = match pollster::block_on(GpuRenderer::new(&config)) {
        Ok(g) => g,
        Err(_) => {
            eprintln!("SKIPPED per_pixel_megabuf_preset_renders: no GPU");
            return;
        }
    };
    let mut registry = EffectRegistry::new();
    registry.register_external(
        "polar lights".to_string(),
        path.to_path_buf(),
        ShaderFormat::MilkDrop,
        None,
    );
    gpu.set_effect_registry(registry);

    let mut pixels = vec![0u8; (480 * 320 * 4) as usize];
    let mut peak: u8 = 0;
    for frame in 0..60usize {
        let mut features = t_viz::fft::features::AudioFeatures {
            bins: [0.4; 512],
            waveform: [0.0; 512],
            ..Default::default()
        };
        features.bass = 0.8;
        features.mid = 0.5;
        features.treble = 0.4;
        features.total_energy = 1.7;
        features.bass_rel = 0.8;
        features.mid_rel = 0.5;
        features.treble_rel = 0.4;
        features.total_energy_rel = 1.7;
        let dt = 1.0 / 60.0;
        gpu.render_frame(&features, frame as f32 * dt, dt, true)
            .expect("render_frame");
        match gpu.readback_pixels(&mut pixels) {
            Ok(()) => {
                for px in pixels.as_chunks::<4>().0 {
                    peak = peak.max(px[0].max(px[1]).max(px[2]));
                }
            }
            Err(GpuError::NotReady) => {}
            Err(e) => panic!("readback: {e}"),
        }
        gpu.advance_readback_cycle();
    }
    eprintln!("  polar lights: 60-frame peak={peak}");
}

/// Differential proof that per-pixel megabuf reads are live: two presets
/// identical except the per-frame value written to `megabuf(100)`, with a
/// static red shape seeding the feedback loop and per-pixel zoom reading
/// the slot back. Under the old zero-stubs both runs render bit-identical
/// frames (zoom 1.0 either way); with live reads the warp zoom differs
/// (1.75 vs 1.0) and the frames diverge.
fn variant_source(mb_value: &str) -> String {
    format!(
        "\
[preset00]
fDecay=0.98
per_frame_1=megabuf(100) = {mb_value};
per_pixel_1=zoom = 1.0 + megabuf(100);
shapecode_0_enabled=1
shapecode_0_sides=16
shapecode_0_x=0.5
shapecode_0_y=0.5
shapecode_0_rad=0.25
shapecode_0_r=1.0
shapecode_0_g=0.2
shapecode_0_b=0.2
shapecode_0_a=1.0
warp_1=`shader_body {{ ret = tex2D(sampler_main, uv).xyz; }}
comp_1=`shader_body {{ ret = tex2D(sampler_main, uv).xyz; }}
"
    )
}

fn render_variant(src: &str) -> Vec<u8> {
    use t_viz::renderer::{GpuRenderer, RenderConfig, TransitionSpeed};
    use t_viz::shaders::ShaderFormat;
    use t_viz::vis::EffectRegistry;

    let config = RenderConfig {
        width: 240,
        height: 160,
        grid_width: 60,
        grid_height: 20,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };
    let mut gpu = pollster::block_on(GpuRenderer::new(&config)).expect("renderer");
    let dir = std::env::temp_dir().join("t-viz-perpixel-mb");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("variant_{}.milk", src.len()));
    std::fs::write(&path, src).unwrap();
    let mut registry = EffectRegistry::new();
    registry.register_external("variant".to_string(), path, ShaderFormat::MilkDrop, None);
    gpu.set_effect_registry(registry);

    let mut pixels = vec![0u8; (240 * 160 * 4) as usize];
    for frame in 0..30usize {
        // Fixed features: no rand()/audio variance between the two runs.
        let features = t_viz::fft::features::AudioFeatures {
            bins: [0.4; 512],
            waveform: [0.0; 512],
            ..Default::default()
        };
        let dt = 1.0 / 60.0;
        gpu.render_frame(&features, frame as f32 * dt, dt, true)
            .expect("render_frame");
        let _ = gpu.readback_pixels(&mut pixels);
        gpu.advance_readback_cycle();
    }
    pixels
}

#[test]
#[ignore = "requires a GPU adapter"]
fn per_pixel_megabuf_reads_drive_warp() {
    let a = render_variant(&variant_source("0.75"));
    let b = render_variant(&variant_source("0.0"));
    let mut diff = 0usize;
    for (ca, cb) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        let dr = (ca[0] as i32 - cb[0] as i32).abs();
        let dg = (ca[1] as i32 - cb[1] as i32).abs();
        let db = (ca[2] as i32 - cb[2] as i32).abs();
        if dr + dg + db > 12 {
            diff += 1;
        }
    }
    eprintln!("  per-pixel mb differential: {diff}/{} pixels", 240 * 160);
    assert!(
        diff > 100,
        "per-pixel megabuf reads look stubbed: mb=0.75 vs mb=0.0 render identically"
    );
}
