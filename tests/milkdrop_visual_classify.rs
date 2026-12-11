//! MilkDrop visual classification gate (sampled, v3).
//!
//! Ports the `shadertoy_corpus.rs` `analyze_frame_pixels` machinery to the
//! MilkDrop pack: N frames at 480x320 per preset with beat-pulsing +
//! sustained-loud synthetic audio through the REAL `GpuRenderer` production
//! path. v3 tracks EVERY frame (peak channel, avg brightness, consecutive
//! pixel-delta) instead of sampled frames.
//!
//! History: v2's all-frames tracking fixed the v1 single-sample black test,
//! but the 2026-09-10 full-sweep user review showed two remaining defects:
//! - the `flat` test looked only at the LAST frame — a preset animating for
//!   299 frames whose final frame lands on a uniform-color moment (white
//!   washout under sustained audio, "brief flat black when no audio") filed
//!   under flat;
//! - the pixel-delta threshold (3 LSB total per pixel) misses slow smooth
//!   animation (hue cycling <1 LSB/frame/channel, sub-texel optical flow) —
//!   those presets showed `active=0` and filed under static.
//!
//! Taxonomy:
//! - `black`:  peak channel <= 8 on EVERY frame — nothing was ever visible
//! - `dim`:    visible but visually near-black on average (avg < 0.02, or
//!   frozen with >= 90% dark frames) — tiny/thin features, brief flashes,
//!   mostly-dark cycles; the user-review bucket
//! - `flat`:   EVERY frame flat AND the same single color all run
//! - `static`: renders content but no consecutive pair ever registers the
//!   motion signal (>3 LSB on >= 0.1% of pixels) OR the any-change signal
//!   (>= 1% of pixels changed at all)
//! - `animated`: everything else
//!
//! Long-run hardening: per-preset panics/errors are isolated (error entry +
//! renderer rebuild, run continues), the renderer is rebuilt every 500
//! presets (driver-side resource accumulation across ~10k pipeline swaps),
//! and every completed preset appends to a JSONL checkpoint
//! (`target/milkdrop-visual-classify-checkpoint.jsonl`) so an interrupted
//! multi-hour run resumes where it stopped — just rerun the same command.
//! Records are tagged with the harness version + frame count; stale entries
//! (older classifier, different frames) are ignored — delete the checkpoint
//! file to force a full re-run.
//!
//! Ignored by default — needs a GPU adapter + the `p-viz-preset-pack`
//! sibling checkout. Run on demand:
//!
//! ```text
//! cargo test --test milkdrop_visual_classify --release -- --ignored --nocapture
//! T_VIZ_CLASSIFY_LIMIT=50 cargo test --test milkdrop_visual_classify --release -- --ignored --nocapture
//! T_VIZ_CLASSIFY_FILTER="2077.0001,Mig_" cargo test --test milkdrop_visual_classify --release -- --ignored --nocapture
//! ```
//!
//! Filtered/limited runs write `target/milkdrop-visual-classification-filtered.json`
//! so they never clobber a full-sweep report.
//!
//! Env gates: `T_VIZ_CLASSIFY_LIMIT` (max presets, default all),
//! `T_VIZ_CLASSIFY_FRAMES` (default 300), `T_VIZ_CLASSIFY_FILTER`
//! (comma-separated case-insensitive name substrings),
//! `T_VIZ_CLASSIFY_RESUME=0` (ignore + rewrite the checkpoint).

use std::io::Write;
use std::path::{Path, PathBuf};

use t_viz::fft::features::AudioFeatures;
use t_viz::renderer::{GpuError, GpuRenderer, RenderConfig, TransitionSpeed};
use t_viz::shaders::ShaderFormat;
use t_viz::vis::EffectRegistry;

const PACK_DIR: &str = "../p-viz-preset-pack/milkdrop";
const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const DEFAULT_FRAMES: usize = 300;
const BEAT_PERIOD: usize = 45;
const SUSTAIN_START: usize = 20;
const SUSTAIN_END: usize = 32;
const BLACK_MAX: u8 = 8;
const DIM_AVG: f32 = 0.02;
const MOVING_RATIO: f32 = 0.001;
const SHIFT_RATIO: f32 = 0.01;
const RENDERER_REBUILD_EVERY: usize = 500;
const CHECKPOINT_PATH: &str = "target/milkdrop-visual-classify-checkpoint.jsonl";
const HARNESS: &str = "v3-all-frames";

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

fn name_filters() -> Vec<String> {
    std::env::var("T_VIZ_CLASSIFY_FILTER")
        .ok()
        .map(|v| {
            v.split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn resume_enabled() -> bool {
    std::env::var("T_VIZ_CLASSIFY_RESUME")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("off"))
        .unwrap_or(true)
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
    // The MilkDrop path (uniforms + EngineAudio) reads the _rel bands, so
    // mirror the synthetic pulse into them; otherwise every audio gate sees
    // zeros and the taxonomy over-counts black.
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
    // Binding-33 wave_data is uploaded from EngineAudio's milkdrop_bins_l/r +
    // waveform_l/r; leaving them zeroed starves every spectrum/waveform-driven
    // custom wave (and the builtin wave). Feed a shaped stereo spectrum and a
    // stereo waveform with a small L/R offset.
    for (i, b) in f.milkdrop_bins_l.iter_mut().enumerate() {
        let rolloff = 1.0 - (i as f32 / 512.0) * 0.6;
        *b = (0.2 + 0.6 * bass / 4.0)
            * rolloff
            * (0.8 + 0.2 * (i as f32 * 0.11 + frame as f32 * 0.13).sin());
    }
    for (i, b) in f.milkdrop_bins_r.iter_mut().enumerate() {
        *b = f.milkdrop_bins_l[(i + 16) % 512] * 0.9;
    }
    let wave_amp = 0.2 + bass / 5.0;
    for (i, s) in f.waveform.iter_mut().enumerate() {
        *s = ((i as f32 / 512.0) * std::f32::consts::TAU * 8.0).sin() * wave_amp;
    }
    for (i, s) in f.waveform_l.iter_mut().enumerate() {
        *s = f.waveform[i];
    }
    for (i, s) in f.waveform_r.iter_mut().enumerate() {
        *s = f.waveform[(i + 8) % 512] * 0.9;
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

/// Pixel change counts between two frames: pixels moved by > 3 total LSB
/// (motion/flash) and pixels changed at all (slow hue cycles / fades).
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

/// Per-preset accumulation over ALL rendered frames.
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

struct Record {
    name: String,
    bucket: &'static str,
    tracker: PresetTracker,
    color: [u8; 4],
    error: Option<String>,
}

impl Record {
    fn entry_json(&self, include_color: bool) -> serde_json::Value {
        let mut v = serde_json::json!({
            "name": self.name,
            "peak_max": self.tracker.peak_max,
            "avg_brightness": self.tracker.avg(),
            "moving_frames": self.tracker.moving_frames,
            "first_active_frame": self.tracker.first_active,
            "shifting_frames": self.tracker.shifting_frames,
            "first_shift_frame": self.tracker.first_shift,
            "dark_ratio": self.tracker.dark_ratio(),
        });
        if include_color {
            v["color"] = serde_json::json!(self.color);
        }
        v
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
#[ignore = "sampled MilkDrop visual classification soak; run with `cargo test --test milkdrop_visual_classify --release -- --ignored --nocapture`"]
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

    let filters = name_filters();
    let limited = preset_limit().is_some();
    let mut files: Vec<PathBuf> = std::fs::read_dir(presets_dir)
        .expect("read pack milkdrop dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "milk"))
        .filter(|p| {
            filters.is_empty()
                || filters.iter().any(|f| {
                    p.file_name()
                        .map(|s| s.to_string_lossy().to_lowercase().contains(f))
                        .unwrap_or(false)
                })
        })
        .collect();
    files.sort();
    if let Some(limit) = preset_limit() {
        files.truncate(limit);
    }
    let total = files.len();
    let frames = frame_count().max(2);
    println!(
        "Classifying {total} presets, {frames} frames each at {WIDTH}x{HEIGHT} (all-frames tracking, harness v3)"
    );

    // Checkpoint/resume: presets completed by an interrupted run are skipped;
    // the frame count is part of each record so a 90-frame partial never
    // pollutes a 300-frame run.
    let mut checkpoint: std::collections::HashMap<String, serde_json::Value> =
        std::collections::HashMap::new();
    if resume_enabled() {
        if let Ok(text) = std::fs::read_to_string(CHECKPOINT_PATH) {
            for line in text.lines() {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
                    continue;
                };
                if v.get("frames").and_then(|f| f.as_u64()) != Some(frames as u64)
                    || v.get("harness").and_then(|h| h.as_str()) != Some(HARNESS)
                {
                    continue;
                }
                if let Some(name) = v.get("name").and_then(|n| n.as_str()) {
                    checkpoint.insert(name.to_string(), v);
                }
            }
        }
        if !checkpoint.is_empty() {
            println!("Resuming: {} presets already classified", checkpoint.len());
        }
    }
    let mut checkpoint_opts = std::fs::OpenOptions::new();
    checkpoint_opts.create(true);
    if resume_enabled() {
        checkpoint_opts.append(true);
    } else {
        checkpoint_opts.write(true).truncate(true);
    }
    let mut checkpoint_out = checkpoint_opts.open(CHECKPOINT_PATH).ok();

    if !filters.is_empty() || limited {
        eprintln!(
            "NOTE: filtered/limited run — report written to target/milkdrop-visual-classification-filtered.json (full reports are not clobbered)"
        );
    }
    let config = render_config();
    let mut gpu = pollster::block_on(GpuRenderer::new(&config)).expect("GpuRenderer initializes");
    let mut pixels = vec![0u8; (WIDTH * HEIGHT * 4) as usize];

    let mut records: Vec<serde_json::Value> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut resumed = 0usize;
    let mut rebuilt = 0usize;

    for (idx, path) in files.iter().enumerate() {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if checkpoint.contains_key(&name) {
            resumed += 1;
            continue;
        }

        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut registry = EffectRegistry::new();
            registry.register_external(name.clone(), path.clone(), ShaderFormat::MilkDrop, None);
            gpu.set_effect_registry(registry);

            let (mut bass_att, mut mid_att, mut treble_att) = (0.5f32, 0.5f32, 0.5f32);
            let mut tracker = PresetTracker::new();
            let mut last_stats: Option<FrameStats> = None;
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
                        last_stats = Some(tracker.observe(frame, &pixels));
                    }
                    Err(GpuError::NotReady) => {}
                    Err(e) => {
                        failed = Some(format!("readback: {e}"));
                        break;
                    }
                }
                gpu.advance_readback_cycle();
            }
            (tracker, last_stats, failed)
        }));

        let record = match run {
            Ok((tracker, Some(stats), None)) => Outcome::Done(tracker, stats),
            Ok((_, _, Some(err))) => Outcome::Failed(err),
            Ok((_, None, None)) => Outcome::Failed("no readback samples".to_string()),
            Err(p) => Outcome::Failed(format!("panic: {}", panic_msg(p))),
        };
        let record = match record {
            Outcome::Done(tracker, stats) => {
                let bucket: &'static str = if tracker.peak_max <= BLACK_MAX {
                    "black"
                } else if tracker.flat_frames == tracker.frames_seen
                    && tracker.flat_colors.len() == 1
                {
                    "flat"
                } else if tracker.avg() < DIM_AVG
                    || (tracker.moving_frames == 0
                        && tracker.shifting_frames == 0
                        && tracker.dark_ratio() >= 0.9)
                {
                    "dim"
                } else if tracker.moving_frames == 0 && tracker.shifting_frames == 0 {
                    "static"
                } else {
                    "animated"
                };
                Record {
                    name: name.clone(),
                    bucket,
                    tracker,
                    color: stats.first_pixel,
                    error: None,
                }
            }
            Outcome::Failed(err) => {
                println!("  FAIL at {name}: {err}");
                // GPU state may be poisoned after an error/panic — rebuild the
                // renderer so one bad preset cannot cascade.
                gpu = pollster::block_on(GpuRenderer::new(&config))
                    .expect("GpuRenderer re-initializes");
                rebuilt += 1;
                Record {
                    name: name.clone(),
                    bucket: "error",
                    tracker: PresetTracker::new(),
                    color: [0, 0, 0, 255],
                    error: Some(err),
                }
            }
        };

        // Append to the checkpoint so an interrupted run resumes here.
        let line = record_json(&record, frames);
        if let Some(f) = checkpoint_out.as_mut() {
            let _ = writeln!(f, "{line}");
            let _ = f.flush();
        }
        names.push(name.clone());
        records.push(line);

        // Preemptive renderer rebuild: ~10k pipeline/bind-group swaps can
        // accumulate driver-side resources on 8GB cards mid-soak.
        if (idx + 1) % RENDERER_REBUILD_EVERY == 0 {
            gpu =
                pollster::block_on(GpuRenderer::new(&config)).expect("GpuRenderer re-initializes");
            rebuilt += 1;
        }

        if (names.len() + resumed).is_multiple_of(500) || idx + 1 == total {
            let mut counts = [0usize; 6];
            for r in &records {
                let b = r["bucket"].as_str().unwrap_or("?");
                counts[match b {
                    "black" => 0,
                    "dim" => 1,
                    "flat" => 2,
                    "static" => 3,
                    "animated" => 4,
                    _ => 5,
                }] += 1;
            }
            println!(
                "  progress {}/{} animated={} black={} dim={} flat={} static={} errors={} (resumed {resumed}, renderer rebuilds {rebuilt})",
                idx + 1,
                total,
                counts[4],
                counts[0],
                counts[1],
                counts[2],
                counts[3],
                counts[5],
            );
        }
    }

    // Merge checkpoint records (prefix) with this run's records.
    let mut black = Vec::new();
    let mut dim = Vec::new();
    let mut static_imgs = Vec::new();
    let mut flat = Vec::new();
    let mut animated = Vec::new();
    let mut errors = Vec::new();
    for path in &files {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let v = if let Some(c) = checkpoint.get(&name) {
            c.clone()
        } else {
            records
                .iter()
                .find(|v| v["name"].as_str() == Some(name.as_str()))
                .cloned()
                .unwrap_or_default()
        };
        match v["bucket"].as_str().unwrap_or("error") {
            "black" => black.push(v),
            "dim" => dim.push(v),
            "flat" => flat.push(v),
            "static" => static_imgs.push(v),
            "animated" => animated.push(name),
            _ => errors.push((name, v["error"].as_str().unwrap_or("unknown").to_string())),
        }
    }

    println!("\n================ MILKDROP VISUAL CLASSIFICATION ================");
    println!(
        "Total: {total} | animated: {} | black: {} | dim: {} | static: {} | flat: {} | errors: {}",
        animated.len(),
        black.len(),
        dim.len(),
        static_imgs.len(),
        flat.len(),
        errors.len()
    );
    for e in black.iter().take(50) {
        println!(
            "  BLACK: {} peak={} avg={:.5} moving={} first_moving={:?} shifting={}",
            e["name"].as_str().unwrap_or("?"),
            e["peak_max"],
            e["avg_brightness"],
            e["moving_frames"],
            e["first_active_frame"],
            e["shifting_frames"],
        );
    }
    if black.len() > 50 {
        println!("  ... and {} more black", black.len() - 50);
    }
    for e in dim.iter().take(50) {
        println!(
            "  DIM: {} peak={} avg={:.5} moving={} shifting={} first_moving={:?}",
            e["name"].as_str().unwrap_or("?"),
            e["peak_max"],
            e["avg_brightness"],
            e["moving_frames"],
            e["shifting_frames"],
            e["first_active_frame"],
        );
    }
    if dim.len() > 50 {
        println!("  ... and {} more dim", dim.len() - 50);
    }
    for (name, err) in &errors {
        println!("  ERROR: {name} => {err}");
    }

    let report = serde_json::json!({
        "harness": HARNESS,
        "total": total,
        "frames": frames,
        "width": WIDTH,
        "height": HEIGHT,
        "animated": animated.len(),
        "animated_names": animated,
        "black": black,
        "dim": dim,
        "static": static_imgs,
        "flat": flat,
        "errors": errors.iter().map(|(n, e)| serde_json::json!({"name": n, "error": e})).collect::<Vec<_>>(),
    });
    let report_path = if filters.is_empty() && !limited {
        Path::new("target/milkdrop-visual-classification.json")
    } else {
        Path::new("target/milkdrop-visual-classification-filtered.json")
    };
    if let Ok(json) = serde_json::to_string_pretty(&report) {
        let _ = std::fs::create_dir_all("target");
        let _ = std::fs::write(report_path, json);
        println!("Wrote {}", report_path.display());
    }
}

fn record_json(r: &Record, frames: usize) -> serde_json::Value {
    let mut v = r.entry_json(matches!(r.bucket, "flat"));
    v["harness"] = serde_json::json!(HARNESS);
    v["bucket"] = serde_json::json!(r.bucket);
    v["frames"] = serde_json::json!(frames);
    if let Some(e) = &r.error {
        v["error"] = serde_json::json!(e);
    }
    v
}
