//! MilkDrop visual classification gate (sampled).
//!
//! Ports the `shadertoy_corpus.rs` `analyze_frame_pixels` machinery to the
//! MilkDrop pack at a sampled scope: 90 frames at 480x320 per preset with
//! beat-pulsing synthetic audio through the REAL `GpuRenderer` production
//! path, sampling frames 60 and 89 for brightness + pixel-delta taxonomy
//! (black / static / flat-color / animated).
//!
//! Ignored by default — needs a GPU adapter + the `p-viz-preset-pack`
//! sibling checkout. Run on demand:
//!
//! ```text
//! cargo test --test milkdrop_visual_classify -- --ignored --nocapture
//! T_VIZ_CLASSIFY_LIMIT=50 cargo test --test milkdrop_visual_classify -- --ignored --nocapture
//! ```
//!
//! Env gates: `T_VIZ_CLASSIFY_LIMIT` (max presets, default all),
//! `T_VIZ_CLASSIFY_FRAMES` (default 90).

use std::path::{Path, PathBuf};

use t_viz::fft::features::AudioFeatures;
use t_viz::renderer::{GpuError, GpuRenderer, RenderConfig, TransitionSpeed};
use t_viz::shaders::ShaderFormat;
use t_viz::vis::EffectRegistry;

const PACK_DIR: &str = "../p-viz-preset-pack/milkdrop";
const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const DEFAULT_FRAMES: usize = 90;
const BEAT_PERIOD: usize = 45;

fn frame_count() -> usize {
    std::env::var("T_VIZ_CLASSIFY_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_FRAMES)
}

fn preset_limit() -> Option<usize> {
    std::env::var("T_VIZ_CLASSIFY_LIMIT")
        .ok()
        .and_then(|v| v.parse().ok())
}

fn render_config() -> RenderConfig {
    RenderConfig {
        width: WIDTH,
        height: HEIGHT,
        grid_width: (WIDTH / 4).max(1),
        grid_height: (HEIGHT / 8).max(1),
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    }
}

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
    // mirror the synthetic pulse into them; otherwise every audio gate sees
    // zeros and the taxonomy over-counts black.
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

struct FrameStats {
    avg_brightness: f32,
    max_channel: u8,
    first_pixel: [u8; 4],
    is_flat: bool,
}

fn frame_stats(pixels: &[u8]) -> FrameStats {
    let total = pixels.len() / 4;
    let mut sum = 0u64;
    let mut max_channel = 0u8;
    let first_pixel = [pixels[0], pixels[1], pixels[2], pixels[3]];
    let mut is_flat = true;
    for px in pixels.as_chunks::<4>().0 {
        let m = px[0].max(px[1]).max(px[2]);
        max_channel = max_channel.max(m);
        sum += (px[0] as u64 + px[1] as u64 + px[2] as u64) / 3;
        if is_flat && *px != first_pixel {
            is_flat = false;
        }
    }
    FrameStats {
        avg_brightness: sum as f32 / (total as f32 * 255.0),
        max_channel,
        first_pixel,
        is_flat,
    }
}

fn pixel_diff(a: &[u8], b: &[u8]) -> usize {
    let mut diff = 0usize;
    for (ca, cb) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        let dr = (ca[0] as i32 - cb[0] as i32).abs();
        let dg = (ca[1] as i32 - cb[1] as i32).abs();
        let db = (ca[2] as i32 - cb[2] as i32).abs();
        if dr + dg + db > 3 {
            diff += 1;
        }
    }
    diff
}

#[test]
#[ignore = "sampled MilkDrop visual classification soak; run with `cargo test --test milkdrop_visual_classify -- --ignored --nocapture`"]
fn milkdrop_visual_classify_sampled() {
    let presets_dir = Path::new(PACK_DIR);
    if !presets_dir.is_dir() {
        eprintln!("SKIPPED: preset pack not found at {PACK_DIR}");
        return;
    }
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
        eprintln!("SKIPPED milkdrop_visual_classify_sampled: no GPU adapter");
        return;
    }

    let mut files: Vec<PathBuf> = std::fs::read_dir(presets_dir)
        .expect("read pack milkdrop dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "milk"))
        .collect();
    files.sort();
    if let Some(limit) = preset_limit() {
        files.truncate(limit);
    }
    let total = files.len();
    let frames = frame_count().max(2);
    let sample_a = frames * 2 / 3;
    let sample_b = frames - 1;
    println!(
        "Classifying {total} presets, {frames} frames each at {WIDTH}x{HEIGHT} (samples {sample_a}/{sample_b})"
    );

    let config = render_config();
    let mut gpu = pollster::block_on(GpuRenderer::new(&config)).expect("GpuRenderer initializes");
    let mut pixels = vec![0u8; (WIDTH * HEIGHT * 4) as usize];

    let mut black = Vec::new();
    let mut static_imgs = Vec::new();
    let mut flat = Vec::new();
    let mut animated = 0usize;
    let mut errors = Vec::new();

    for (idx, path) in files.iter().enumerate() {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut registry = EffectRegistry::new();
        registry.register_external(name.clone(), path.clone(), ShaderFormat::MilkDrop, None);
        gpu.set_effect_registry(registry);

        let (mut bass_att, mut mid_att, mut treble_att) = (0.5f32, 0.5f32, 0.5f32);
        let mut snap_a: Option<Vec<u8>> = None;
        let mut snap_b: Option<Vec<u8>> = None;
        let mut failed: Option<String> = None;
        for frame in 0..frames {
            let features = pulse_features(frame, &mut bass_att, &mut mid_att, &mut treble_att);
            let dt = 1.0 / 60.0;
            if let Err(e) = gpu.render_frame(&features, frame as f32 * dt, dt, true) {
                failed = Some(format!("render_frame: {e}"));
                break;
            }
            match gpu.readback_pixels(&mut pixels) {
                Ok(()) => {
                    if frame == sample_a {
                        snap_a = Some(pixels.clone());
                    }
                    if frame == sample_b {
                        snap_b = Some(pixels.clone());
                    }
                }
                Err(GpuError::NotReady) => {}
                Err(e) => {
                    failed = Some(format!("readback: {e}"));
                    break;
                }
            }
            gpu.advance_readback_cycle();
        }
        if let Some(err) = failed {
            errors.push((name, err));
            continue;
        }
        let (Some(a), Some(b)) = (snap_a, snap_b) else {
            errors.push((name, "no readback samples".to_string()));
            continue;
        };
        let stats_b = frame_stats(&b);
        let diff = pixel_diff(&a, &b);
        let diff_ratio = diff as f32 / ((WIDTH * HEIGHT) as f32);
        if stats_b.max_channel <= 1 {
            black.push(name);
        } else if stats_b.is_flat {
            flat.push((name, stats_b.first_pixel));
        } else if diff_ratio < 0.001 {
            static_imgs.push((name, stats_b.avg_brightness, stats_b.max_channel, diff));
        } else {
            animated += 1;
        }
        if (idx + 1) % 500 == 0 || idx + 1 == total {
            println!(
                "  progress {}/{} animated={} black={} static={} flat={} errors={}",
                idx + 1,
                total,
                animated,
                black.len(),
                static_imgs.len(),
                flat.len(),
                errors.len()
            );
        }
    }

    println!("\n================ MILKDROP VISUAL CLASSIFICATION ================");
    println!(
        "Total: {total} | animated: {animated} | black: {} | static: {} | flat: {} | errors: {}",
        black.len(),
        static_imgs.len(),
        flat.len(),
        errors.len()
    );
    for name in black.iter().take(50) {
        println!("  BLACK: {name}");
    }
    if black.len() > 50 {
        println!("  ... and {} more black", black.len() - 50);
    }
    for (name, avg, max, diff) in static_imgs.iter().take(50) {
        println!("  STATIC: {name} avg={avg:.3} max={max} diff={diff}");
    }
    if static_imgs.len() > 50 {
        println!("  ... and {} more static", static_imgs.len() - 50);
    }
    for (name, err) in &errors {
        println!("  ERROR: {name} => {err}");
    }

    let report = serde_json::json!({
        "total": total,
        "frames": frames,
        "width": WIDTH,
        "height": HEIGHT,
        "animated": animated,
        "black": black,
        "static": static_imgs.iter().map(|(n, avg, max, diff)| serde_json::json!({
            "name": n, "avg_brightness": avg, "max": max, "diff": diff
        })).collect::<Vec<_>>(),
        "flat": flat.iter().map(|(n, c)| serde_json::json!({"name": n, "color": c})).collect::<Vec<_>>(),
        "errors": errors.iter().map(|(n, e)| serde_json::json!({"name": n, "error": e})).collect::<Vec<_>>(),
    });
    if let Ok(json) = serde_json::to_string_pretty(&report) {
        let _ = std::fs::create_dir_all("target");
        let _ = std::fs::write("target/milkdrop-visual-classification.json", json);
        println!("Wrote target/milkdrop-visual-classification.json");
    }
}
