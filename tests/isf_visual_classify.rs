//! ISF visual classification gate (all-frames, aligned with `milkdrop_visual_classify.rs`).
//!
//! Renders every preset in `../p-viz-preset-pack/isf` (`.zip` and `.fs`) through
//! the REAL production `GpuRenderer` path (including multi-pass ISF 2.0 persistent
//! float buffers, custom pass dimensions, `FLOAT32_FILTERABLE`, and audio uniforms)
//! with beat-pulsing + sustained-loud synthetic audio.
//!
//! Taxonomy (identical to `milkdrop_visual_classify.rs` v3):
//! - `black`:    peak channel <= 8 on EVERY frame
//! - `dim`: visible but visually near-black on average (avg < 0.02, or
//!   frozen with >= 90% dark frames)
//! - `flat`: EVERY frame flat AND the same single color all run
//! - `static`: renders content but no consecutive pair registers motion
//!   (>3 LSB on >= 0.1% of pixels) or shift (>= 1% changed)
//! - `animated`: everything else
//! - `errors`:   compile/init/render error or panic (isolated per preset)
//!
//! Ignored by default — needs a GPU adapter + sibling `p-viz-preset-pack`.
//! Run on demand:
//!
//! ```text
//! cargo test --test isf_visual_classify --release -- --ignored --nocapture
//! T_VIZ_ISF_LIMIT=25 cargo test --test isf_visual_classify --release -- --ignored --nocapture
//! T_VIZ_ISF_FILTER="Fluid,IM-" cargo test --test isf_visual_classify --release -- --ignored --nocapture
//! ```
//!
//! Full runs write `target/isf-visual-classification.json`; filtered or limited
//! runs write `target/isf-visual-classification-filtered.json`.

use std::path::{Path, PathBuf};

use t_viz::fft::features::AudioFeatures;
use t_viz::renderer::{GpuError, GpuRenderer, RenderConfig, TransitionSpeed};
use t_viz::shaders::ShaderFormat;
use t_viz::vis::EffectRegistry;

const PACK_DIR: &str = "../p-viz-preset-pack/isf";
const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const DEFAULT_FRAMES: usize = 180;
const BEAT_PERIOD: usize = 45;
const SUSTAIN_START: usize = 20;
const SUSTAIN_END: usize = 32;
const BLACK_MAX: u8 = 8;
const DIM_AVG: f32 = 0.02;
const MOVING_RATIO: f32 = 0.001;
const SHIFT_RATIO: f32 = 0.01;
const RENDERER_REBUILD_EVERY: usize = 100;
const HARNESS: &str = "isf-v3-all-frames";

fn frame_count() -> usize {
    std::env::var("T_VIZ_ISF_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_FRAMES)
}

fn preset_limit() -> Option<usize> {
    std::env::var("T_VIZ_ISF_LIMIT")
        .ok()
        .and_then(|v| v.parse().ok())
}

fn name_filters() -> Vec<String> {
    std::env::var("T_VIZ_ISF_FILTER")
        .ok()
        .map(|v| {
            v.split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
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
    let phase = frame % BEAT_PERIOD;
    let on_beat = phase < 3;
    let sustain = (SUSTAIN_START..SUSTAIN_END).contains(&phase);
    let bass = if on_beat {
        4.0
    } else if sustain {
        2.2
    } else {
        0.05
    };
    let mid = if on_beat {
        1.5
    } else if sustain {
        1.1
    } else {
        0.1 + 0.02 * (frame as f32 * 0.11).sin()
    };
    let treble = if on_beat {
        1.2
    } else if sustain {
        0.9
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
    f.bass_rel = bass;
    f.mid_rel = mid;
    f.treble_rel = treble;
    f.total_energy_rel = bass + mid + treble;
    f.beat = on_beat;
    f.spectral_flux = if on_beat { 0.8 } else { 0.02 };
    for (i, bin) in f.bins.iter_mut().enumerate() {
        *bin = if i < 128 {
            0.25 + 0.55 * bass / 2.5
        } else {
            0.2
        };
    }
    let wave_amp = 0.2 + bass / 5.0;
    for (i, s) in f.waveform.iter_mut().enumerate() {
        *s = ((i as f32 / 512.0) * std::f32::consts::TAU * 8.0).sin() * wave_amp;
    }
    f.linear_bins_l = f.bins;
    f.linear_bins_r = f.bins;
    f.waveform_l = f.waveform;
    f.waveform_r = f.waveform;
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

fn pixel_change(a: &[u8], b: &[u8]) -> (usize, usize) {
    let mut moved = 0usize;
    let mut changed = 0usize;
    for (ca, cb) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        let dr = (ca[0] as i32 - cb[0] as i32).abs();
        let dg = (ca[1] as i32 - cb[1] as i32).abs();
        let db = (ca[2] as i32 - cb[2] as i32).abs();
        let total = dr + dg + db;
        if total > 3 {
            moved += 1;
            changed += 1;
        } else if total > 0 {
            changed += 1;
        }
    }
    (moved, changed)
}

struct PresetTracker {
    prev: Vec<u8>,
    has_prev: bool,
    peak_max: u8,
    avg_sum: f64,
    frames_seen: usize,
    dark_frames: usize,
    flat_frames: usize,
    flat_colors: Vec<[u8; 4]>,
    moving_frames: usize,
    shifting_frames: usize,
    first_active: Option<usize>,
    first_shift: Option<usize>,
}

impl PresetTracker {
    fn new() -> Self {
        Self {
            prev: vec![0u8; (WIDTH * HEIGHT * 4) as usize],
            has_prev: false,
            peak_max: 0,
            avg_sum: 0.0,
            frames_seen: 0,
            dark_frames: 0,
            flat_frames: 0,
            flat_colors: Vec::new(),
            moving_frames: 0,
            shifting_frames: 0,
            first_active: None,
            first_shift: None,
        }
    }

    fn observe(&mut self, frame: usize, pixels: &[u8]) -> FrameStats {
        let stats = frame_stats(pixels);
        self.peak_max = self.peak_max.max(stats.max_channel);
        self.avg_sum += stats.avg_brightness as f64;
        self.frames_seen += 1;
        if stats.max_channel <= BLACK_MAX {
            self.dark_frames += 1;
        }
        if stats.is_flat {
            self.flat_frames += 1;
            if self.flat_colors.len() < 4 && !self.flat_colors.contains(&stats.first_pixel) {
                self.flat_colors.push(stats.first_pixel);
            }
        }
        if self.has_prev {
            let total = (WIDTH * HEIGHT) as f32;
            let (moved, changed) = pixel_change(&self.prev, pixels);
            if moved as f32 / total >= MOVING_RATIO {
                self.moving_frames += 1;
                if self.first_active.is_none() {
                    self.first_active = Some(frame);
                }
            }
            if changed as f32 / total >= SHIFT_RATIO {
                self.shifting_frames += 1;
                if self.first_shift.is_none() {
                    self.first_shift = Some(frame);
                }
            }
        }
        self.prev.copy_from_slice(pixels);
        self.has_prev = true;
        stats
    }

    fn avg(&self) -> f32 {
        (self.avg_sum / self.frames_seen.max(1) as f64) as f32
    }

    fn dark_ratio(&self) -> f32 {
        self.dark_frames as f32 / self.frames_seen.max(1) as f32
    }
}

enum Outcome {
    Done(PresetTracker, FrameStats),
    Failed(String),
}

fn panic_msg(p: Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<String>()
        .cloned()
        .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_else(|| "unknown panic".to_string())
}

#[test]
#[ignore = "full ISF pack GPU visual classification; run with `cargo test --test isf_visual_classify --release -- --ignored --nocapture`"]
fn isf_visual_classify_all() {
    let dir = Path::new(PACK_DIR);
    let Ok(entries) = std::fs::read_dir(dir) else {
        eprintln!("preset pack not found at {} — skipping", dir.display());
        return;
    };
    let filters = name_filters();
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "zip" || e == "fs"))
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
    let limited = if let Some(limit) = preset_limit() {
        let was_trimmed = limit < files.len();
        files.truncate(limit);
        was_trimmed
    } else {
        false
    };
    let frames = frame_count();

    let cfg = render_config();
    let mut renderer = match pollster::block_on(GpuRenderer::new(&cfg)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Skipping (no GPU adapter): {e:?}");
            return;
        }
    };

    let mut pixels = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
    let mut animated: Vec<String> = Vec::new();
    let mut black: Vec<serde_json::Value> = Vec::new();
    let mut dim: Vec<serde_json::Value> = Vec::new();
    let mut static_imgs: Vec<serde_json::Value> = Vec::new();
    let mut flat: Vec<serde_json::Value> = Vec::new();
    let mut errors: Vec<serde_json::Value> = Vec::new();

    let total = files.len();
    let start = std::time::Instant::now();
    println!("Classifying {total} ISF presets ({frames} frames @ {WIDTH}x{HEIGHT})...");

    for (idx, path) in files.iter().enumerate() {
        if idx > 0
            && idx % RENDERER_REBUILD_EVERY == 0
            && let Ok(r) = pollster::block_on(GpuRenderer::new(&cfg))
        {
            renderer = r;
        }

        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_string();

        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut reg = EffectRegistry::new();
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("isf")
                .to_string();
            reg.register_external(stem, path.clone(), ShaderFormat::GlslGeneric, None);
            renderer.set_effect_registry(reg);

            // Force compile/init synchronously and catch errors explicitly.
            {
                let effects = renderer.get_effects_clone();
                let mut guard = effects.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(ref mut r) = *guard
                    && let Err(e) = r.get_or_compile_effect(0, &renderer.device, &renderer.config)
                {
                    return Outcome::Failed(e);
                }
            }

            let mut tracker = PresetTracker::new();
            let mut last_stats = FrameStats {
                avg_brightness: 0.0,
                max_channel: 0,
                first_pixel: [0; 4],
                is_flat: true,
            };
            let mut bass_att = 0.0f32;
            let mut mid_att = 0.0f32;
            let mut treble_att = 0.0f32;

            for f in 0..frames {
                let features = pulse_features(f, &mut bass_att, &mut mid_att, &mut treble_att);
                if let Err(e) = renderer.render_frame(&features, f as f32 / 60.0, 1.0 / 60.0, false)
                {
                    return Outcome::Failed(format!("render_frame: {e:?}"));
                }
                match renderer.readback_pixels(&mut pixels) {
                    Ok(()) => {
                        // Skip initial double-buffered frame 0 while pipeline primes.
                        if f >= 1 {
                            last_stats = tracker.observe(f, &pixels);
                        }
                    }
                    Err(GpuError::NotReady) => {}
                    Err(e) => return Outcome::Failed(format!("readback: {e:?}")),
                }
                renderer.advance_readback_cycle();
            }
            Outcome::Done(tracker, last_stats)
        }));

        match outcome {
            Ok(Outcome::Done(tracker, last)) => {
                let is_static = tracker.moving_frames == 0 && tracker.shifting_frames == 0;
                let entry = |include_color: bool| {
                    let mut v = serde_json::json!({
                        "name": name,
                        "peak_max": tracker.peak_max,
                        "avg_brightness": tracker.avg(),
                        "moving_frames": tracker.moving_frames,
                        "first_active_frame": tracker.first_active,
                        "shifting_frames": tracker.shifting_frames,
                        "first_shift_frame": tracker.first_shift,
                        "dark_ratio": tracker.dark_ratio(),
                    });
                    if include_color {
                        v["color"] = serde_json::json!(last.first_pixel);
                    }
                    v
                };

                if tracker.peak_max <= BLACK_MAX {
                    println!("[{:3}/{:3}] BLACK    {name}", idx + 1, total);
                    black.push(entry(false));
                } else if tracker.flat_frames == tracker.frames_seen
                    && tracker.flat_colors.len() == 1
                {
                    println!(
                        "[{:3}/{:3}] FLAT     {name} color={:?}",
                        idx + 1,
                        total,
                        last.first_pixel
                    );
                    flat.push(entry(true));
                } else if tracker.avg() < DIM_AVG || (is_static && tracker.dark_ratio() >= 0.90) {
                    println!(
                        "[{:3}/{:3}] DIM      {name} peak={} avg={:.4} moving={}",
                        idx + 1,
                        total,
                        tracker.peak_max,
                        tracker.avg(),
                        tracker.moving_frames
                    );
                    dim.push(entry(false));
                } else if is_static {
                    println!(
                        "[{:3}/{:3}] STATIC   {name} peak={} avg={:.3}",
                        idx + 1,
                        total,
                        tracker.peak_max,
                        tracker.avg()
                    );
                    static_imgs.push(entry(false));
                } else {
                    animated.push(name);
                }
            }
            Ok(Outcome::Failed(err)) => {
                println!("[{:3}/{:3}] ERROR    {name} => {err}", idx + 1, total);
                errors.push(serde_json::json!({"name": name, "error": err}));
                if let Ok(r) = pollster::block_on(GpuRenderer::new(&cfg)) {
                    renderer = r;
                }
            }
            Err(panic) => {
                let msg = format!("panic: {}", panic_msg(panic));
                println!("[{:3}/{:3}] PANIC    {name} => {msg}", idx + 1, total);
                errors.push(serde_json::json!({"name": name, "error": msg}));
                if let Ok(r) = pollster::block_on(GpuRenderer::new(&cfg)) {
                    renderer = r;
                }
            }
        }
    }

    let elapsed = start.elapsed();
    println!("\n================ ISF VISUAL CLASSIFICATION ================");
    println!(
        "Total: {total} ({:.1?}) | animated: {} | black: {} | dim: {} | static: {} | flat: {} | errors: {}",
        elapsed,
        animated.len(),
        black.len(),
        dim.len(),
        static_imgs.len(),
        flat.len(),
        errors.len()
    );

    let report = serde_json::json!({
        "harness": HARNESS,
        "total": total,
        "frames": frames,
        "width": WIDTH,
        "height": HEIGHT,
        "duration_secs": elapsed.as_secs_f64(),
        "animated": animated.len(),
        "animated_names": animated,
        "black": black,
        "dim": dim,
        "static": static_imgs,
        "flat": flat,
        "errors": errors,
    });
    let report_path = if filters.is_empty() && !limited {
        Path::new("target/isf-visual-classification.json")
    } else {
        Path::new("target/isf-visual-classification-filtered.json")
    };
    let _ = std::fs::create_dir_all("target");
    let json = serde_json::to_string_pretty(&report).expect("serialize isf report");
    std::fs::write(report_path, json).expect("write isf classification JSON");
    println!("Wrote {}", report_path.display());
}
