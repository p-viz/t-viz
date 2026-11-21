//! MilkDrop fixture test suite.
//!
//! Exercises the concise hand-crafted `.milk` corpus in
//! `tests/fixtures/milkdrop/` through the full parse -> transpile ->
//! validate pipeline. This is the fast, CI-friendly replacement for the
//! old `test_milk_presets_compilation` that ran every preset in the 9802
//! `presets/debugging/milkdrop` corpus (~500s).
//!
//! l-viz (`l_viz::transpile_contract`) is the production MilkDrop
//! transpile engine, so fixture coverage here mirrors l-viz's own
//! `shaders/test-shaders/` suite:
//!
//! * blank / basic params           — `blank.milk`, `basic-line.milk`
//! * per-frame equations            — `per-frame*.milk`
//! * per-pixel equations            — `per-pixel.milk`
//! * built-in waves / wavecode      — `wave-*.milk`, `wavecode*.milk`
//! * spectrum wavecodes             — `wavecode-spectrum.milk`
//! * noise lq / hq composite        — `composite-noise{-vol}-{lq,hq}.milk`
//! * custom shapes                  — `shape-*.milk`
//! * beat detection                 — `beatdetect-bass-mid-treb.milk`
//! * megabuf / loop()               — `nseel-loop-megabuf.milk`
//! * rand / case-insensitive, HLSL preproc, texpack — `rand-case-insensitive.milk`,
//!   `warp-ifdef-float1.milk`, `composite-getpixel-preproc.milk`, `composite-texpack.milk`
//!
//! The default tests are CPU-only (no wgpu device needed). A companion
//! `#[ignore]`d GPU test performs the full compile + init + render of every
//! fixture, mirroring the old corpus-wide test; run it manually with:
//!
//! ```text
//! cargo test --test milkdrop_fixtures -- --ignored
//! ```

use std::path::{Path, PathBuf};

use t_viz::fft::AudioFeatures;
use t_viz::renderer::texture::{create_audio_texture, create_render_texture};
use t_viz::renderer::{RenderConfig, TransitionSpeed};
use t_viz::shaders::{is_milk_content, load_shader_as_effect, parse_milk_file, read_shader_source};
use t_viz::vis::VisualEffect;

const FIXTURES_DIR: &str = "tests/fixtures/milkdrop";
const MIN_FIXTURES: usize = 25;

/// All `.milk` fixture files, sorted for deterministic output.
fn fixture_files() -> Vec<PathBuf> {
    let dir = Path::new(FIXTURES_DIR);
    assert!(
        dir.is_dir(),
        "milkdrop fixture directory missing: {FIXTURES_DIR}"
    );
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("failed to read fixtures directory")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|e| e == "milk").unwrap_or(false))
        .collect();
    files.sort();
    files
}

fn fixture_source(name: &str) -> String {
    std::fs::read_to_string(Path::new(FIXTURES_DIR).join(name))
        .unwrap_or_else(|e| panic!("failed to read fixture {name}: {e}"))
}

/// Parse a fragment WGSL stage with naga and run full validation.
fn validate_wgsl(wgsl: &str, fixture: &str, pass: &str) {
    let module = naga::front::wgsl::parse_str(wgsl)
        .unwrap_or_else(|e| panic!("[{fixture}] naga parse failed for {pass}:\n{e:?}\n{wgsl}"));
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    validator
        .validate(&module)
        .unwrap_or_else(|e| panic!("[{fixture}] naga validation failed for {pass}:\n{e:?}"));
}

/// The main gate: every fixture must parse via l-viz, transpile to
/// warp/composite/per-pixel WGSL, and pass naga validation.
#[test]
fn milkdrop_fixtures_transpile_and_validate() {
    let files = fixture_files();
    assert!(
        files.len() >= MIN_FIXTURES,
        "expected at least {MIN_FIXTURES} milk fixtures, found {}",
        files.len()
    );

    let mut failures: Vec<String> = Vec::new();
    for path in &files {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");
        let src = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));

        let contract = match l_viz::transpile_contract(&src) {
            Ok(c) => c,
            Err(e) => {
                failures.push(format!("{}: transpile: {e}", path.display()));
                continue;
            }
        };

        if let Some(warp) = &contract.warp {
            validate_wgsl(warp, stem, "warp");
        } else {
            failures.push(format!("{}: missing warp shader", path.display()));
        }
        if let Some(comp) = &contract.composite {
            validate_wgsl(comp, stem, "composite");
        } else {
            failures.push(format!("{}: missing composite shader", path.display()));
        }
        if let Some(per_pixel) = &contract.per_pixel {
            validate_wgsl(per_pixel, stem, "per_pixel");
        }
    }

    assert!(
        failures.is_empty(),
        "{} milk fixture(s) failed to transpile/validate:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Fixtures that define per_pixel_* must actually emit a per-pixel fragment
/// shader through the l-viz contract.
#[test]
fn milkdrop_fixtures_per_pixel_emitted_when_defined() {
    for name in ["per-pixel.milk", "beatdetect-bass-mid-treb.milk"] {
        let src = fixture_source(name);
        let contract =
            l_viz::transpile_contract(&src).unwrap_or_else(|e| panic!("transpile {name}: {e}"));
        assert!(
            contract.per_pixel.is_some(),
            "{name} defines per_pixel equations but emitted no per_pixel WGSL"
        );
    }
}

/// Fixtures without per_pixel_* must not emit a per-pixel shader.
#[test]
fn milkdrop_fixtures_per_pixel_absent_when_not_defined() {
    for name in [
        "blank.milk",
        "per-frame.milk",
        "wave-line.milk",
        "composite-noise-lq.milk",
        "nseel-loop-megabuf.milk",
    ] {
        let src = fixture_source(name);
        let contract =
            l_viz::transpile_contract(&src).unwrap_or_else(|e| panic!("transpile {name}: {e}"));
        assert!(
            contract.per_pixel.is_none(),
            "{name} has no per_pixel equations but emitted per_pixel WGSL"
        );
    }
}

/// t-viz's own parser must route fixture fields to the right slots.
#[test]
fn milkdrop_fixtures_t_viz_parser_routing() {
    // per_pixel routing (§13.1): per_pixel_* keys populate both per_pixel_eqs
    // and per_vertex_eqs so the 32x24 warp displacement field evaluates them.
    let preset = parse_milk_file(&Path::new(FIXTURES_DIR).join("per-pixel.milk")).unwrap();
    assert!(!preset.per_pixel_eqs.is_empty(), "per_pixel_eqs empty");
    assert!(
        preset.per_pixel_eqs[0].contains("zoom"),
        "per_pixel eq should reference zoom, got: {}",
        preset.per_pixel_eqs[0]
    );
    assert_eq!(
        preset.per_vertex_eqs, preset.per_pixel_eqs,
        "per_pixel_* equations must route into per_vertex_eqs for the warp field"
    );

    // per_frame_init + megabuf equations land in per_frame_init_eqs.
    let preset = parse_milk_file(&Path::new(FIXTURES_DIR).join("nseel-loop-megabuf.milk")).unwrap();
    assert!(
        !preset.per_frame_init_eqs.is_empty(),
        "per_frame_init_eqs empty for megabuf fixture"
    );

    // custom wave equations route to the wavecode slot.
    let preset = parse_milk_file(&Path::new(FIXTURES_DIR).join("wavecode.milk")).unwrap();
    assert!(
        preset.custom_wave_per_point_eqs[0].len() >= 2,
        "custom wave per-point equations not routed"
    );

    // custom shape equations route to the shape slot.
    let preset = parse_milk_file(&Path::new(FIXTURES_DIR).join("shape-per-frame.milk")).unwrap();
    assert!(
        !preset.custom_shape_per_frame_eqs[0].is_empty(),
        "custom shape per-frame equations not routed"
    );

    // composite shader is reconstructed from comp_* keys.
    let preset = parse_milk_file(&Path::new(FIXTURES_DIR).join("composite-noise-lq.milk")).unwrap();
    let comp = preset
        .composite_shader
        .as_ref()
        .unwrap_or_else(|| panic!("composite shader missing"));
    assert!(
        comp.contains("sampler_fw_noise_lq"),
        "composite shader should reference sampler_fw_noise_lq, got: {comp}"
    );
}

/// Every fixture must be detected as MilkDrop content.
#[test]
fn milkdrop_fixtures_detected_as_milk() {
    for path in &fixture_files() {
        let src = std::fs::read_to_string(path).expect("read fixture");
        assert!(
            is_milk_content(&src),
            "{} not detected as MilkDrop content",
            path.display()
        );
    }
}

/// Mirror of the old `test_milk_presets_compilation`: full GPU compile +
/// init + render of every fixture. Requires a wgpu adapter; run on demand:
///
/// ```text
/// cargo test --test milkdrop_fixtures -- --ignored
/// ```
#[test]
#[ignore = "requires a GPU adapter; run on demand with `cargo test --test milkdrop_fixtures -- --ignored`"]
fn milkdrop_fixtures_gpu_compile_render() {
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
            if let Ok((device, queue)) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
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
        eprintln!("No GPU adapter available — skipping GPU fixture compile/render");
        return;
    }
    let dev = device.as_ref().unwrap();
    let q = queue.as_ref().unwrap();

    let render_config = RenderConfig {
        width: 800,
        height: 600,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let files = fixture_files();
    let mut errors: Vec<(String, String)> = Vec::new();
    let mut compiled: usize = 0;

    for path in &files {
        let mut shader_source = match read_shader_source(path) {
            Ok(s) => s,
            Err(e) => {
                errors.push((path.display().to_string(), format!("read: {e}")));
                continue;
            }
        };

        let mut effect = match load_shader_as_effect(&mut shader_source, dev, &render_config) {
            Ok(e) => e,
            Err(e) => {
                errors.push((path.display().to_string(), format!("compile+init: {e}")));
                continue;
            }
        };

        let features = AudioFeatures {
            bins: [0.5; 512],
            waveform: [0.5; 512],
            ..Default::default()
        };

        effect.update(q, &features, 1.0, 0.016, (800, 600));

        let render_target = create_render_texture(dev, &render_config);
        let intermediate_target = create_render_texture(dev, &render_config);
        let mut encoder =
            dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });

        let audio_texture = create_audio_texture(dev);
        effect.bind_textures(
            dev,
            &audio_texture.view,
            &audio_texture.view,
            &audio_texture.view,
            &render_target.view,
            &intermediate_target.view,
        );
        effect.render(
            &mut encoder,
            &render_target.view,
            Some(&intermediate_target.view),
            Some(&render_target.view),
        );

        q.submit(std::iter::once(encoder.finish()));
        // Surface bind group / pipeline validation errors that do not fail at
        // compile time (e.g. wrong texture format, mismatched binding counts).
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());
        compiled += 1;
    }

    for (name, reason) in &errors {
        eprintln!("MilkDrop fixture FAIL: {name} -> {reason}");
    }
    assert_eq!(
        compiled,
        files.len(),
        "expected {} fixtures to compile+render, {} did ({} failure(s))",
        files.len(),
        compiled,
        errors.len()
    );
}

/// Full curated-pack MilkDrop corpus validation (p-viz-preset-pack/milkdrop).
/// Skips gracefully when the pack repo is not checked out as a sibling.
/// Runs full read -> parse -> transpile -> wgpu pipeline compile -> update -> render pass.
#[test]
#[ignore = "comprehensive curated-pack milkdrop GPU compile+render pass; run with `cargo test --test milkdrop_fixtures test_milkdrop_pack_full_validation -- --ignored --nocapture`"]
fn test_milkdrop_pack_full_validation() {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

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
            if let Ok((device, queue)) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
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
        eprintln!("No GPU adapter available — skipping 9802 presets validation");
        return;
    }
    let dev = device.as_ref().unwrap();
    let q = queue.as_ref().unwrap();

    let presets_dir = Path::new("../p-viz-preset-pack/milkdrop");
    if !presets_dir.is_dir() {
        eprintln!(
            "preset pack not found at {} — clone p-viz-preset-pack as a sibling checkout to run",
            presets_dir.display()
        );
        return;
    }

    let mut files: Vec<PathBuf> = std::fs::read_dir(presets_dir)
        .expect("read preset pack milkdrop dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|e| e == "milk").unwrap_or(false))
        .collect();
    files.sort();
    let total_presets = files.len();
    println!(
        "Found {total_presets} MilkDrop presets in {}",
        presets_dir.display()
    );

    // Load the pack's validation baseline if available. The pack is expected
    // to be 100% green, so anything that fails here is a hidden error by
    // definition; the baseline keeps the classification machinery useful if
    // the pack ever gains a known-failing entry.
    let l_viz_report_path = Path::new("../p-viz-preset-pack/validation/milkdrop-baseline.json");
    let l_viz_failed: BTreeSet<String> = if l_viz_report_path.is_file() {
        let content = std::fs::read_to_string(l_viz_report_path).unwrap_or_default();
        let parsed: serde_json::Value = serde_json::from_str(&content).unwrap_or_default();
        parsed["failed_files"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        BTreeSet::new()
    };
    println!(
        "Loaded {} failed presets from l-viz report",
        l_viz_failed.len()
    );

    let render_config = RenderConfig {
        width: 800,
        height: 600,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));

    let num_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(8)
        .min(12);
    println!("Running with {num_threads} worker threads...");

    let next_idx = AtomicUsize::new(0);
    let completed_count = AtomicUsize::new(0);
    let t_viz_failed: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    let start_time = Instant::now();

    std::thread::scope(|s| {
        for _ in 0..num_threads {
            s.spawn(|| {
                let render_target = create_render_texture(dev, &render_config);
                let intermediate_target = create_render_texture(dev, &render_config);
                let audio_texture = create_audio_texture(dev);

                let features = AudioFeatures {
                    bins: [0.5; 512],
                    waveform: [0.5; 512],
                    ..Default::default()
                };

                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= total_presets {
                        break;
                    }
                    let path = &files[idx];
                    let filename = path
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();

                    let mut shader_source = match read_shader_source(path) {
                        Ok(s) => s,
                        Err(e) => {
                            t_viz_failed
                                .lock()
                                .unwrap()
                                .insert(filename, format!("read error: {e}"));
                            completed_count.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                    };

                    let load_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        load_shader_as_effect(&mut shader_source, dev, &render_config)
                    }));

                    let mut effect = match load_res {
                        Ok(Ok(e)) => e,
                        Ok(Err(e)) => {
                            t_viz_failed
                                .lock()
                                .unwrap()
                                .insert(filename, format!("compile/init error: {e}"));
                            completed_count.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                        Err(_) => {
                            t_viz_failed
                                .lock()
                                .unwrap()
                                .insert(filename, "panic during compile/init".to_string());
                            completed_count.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                    };

                    let render_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        effect.update(q, &features, 1.0, 0.016, (800, 600));

                        let mut encoder =
                            dev.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                label: None,
                            });

                        effect.bind_textures(
                            dev,
                            &audio_texture.view,
                            &audio_texture.view,
                            &audio_texture.view,
                            &render_target.view,
                            &intermediate_target.view,
                        );
                        effect.render(
                            &mut encoder,
                            &render_target.view,
                            Some(&intermediate_target.view),
                            Some(&render_target.view),
                        );

                        q.submit(std::iter::once(encoder.finish()));
                    }));

                    if render_res.is_err() {
                        t_viz_failed
                            .lock()
                            .unwrap()
                            .insert(filename, "panic during update/render".to_string());
                    }

                    let done = completed_count.fetch_add(1, Ordering::Relaxed) + 1;
                    if done.is_multiple_of(1000) || done == total_presets {
                        let failed_cnt = t_viz_failed.lock().unwrap().len();
                        println!(
                            "Progress: {}/{} ({:.1}%) - {} passed, {} failed ({:.1}s)",
                            done,
                            total_presets,
                            100.0 * done as f64 / total_presets as f64,
                            done.saturating_sub(failed_cnt),
                            failed_cnt,
                            start_time.elapsed().as_secs_f64()
                        );
                    }
                }
            });
        }
    });

    let _ = dev.poll(wgpu::PollType::wait_indefinitely());
    std::panic::set_hook(prev_hook);
    let elapsed = start_time.elapsed();
    let t_viz_failed = t_viz_failed.into_inner().unwrap();
    let compiled_and_rendered = total_presets.saturating_sub(t_viz_failed.len());

    println!("\n=======================================================");
    println!("           T-VIZ MILKDROP PASS COMPLETE                ");
    println!("=======================================================");
    println!("Total scanned:         {}", total_presets);
    println!("Compiled & Rendered:   {}", compiled_and_rendered);
    println!("Failed presets:        {}", t_viz_failed.len());
    println!("Elapsed time:          {:.2}s", elapsed.as_secs_f64());
    println!("=======================================================");

    // Comparison against l-viz
    let t_failed_set: BTreeSet<String> = t_viz_failed.keys().cloned().collect();
    let failed_in_tviz_only: Vec<_> = t_failed_set.difference(&l_viz_failed).collect();
    let failed_in_lviz_only: Vec<_> = l_viz_failed.difference(&t_failed_set).collect();
    let failed_in_both: Vec<_> = t_failed_set.intersection(&l_viz_failed).collect();

    println!("\n================ COMPARISON WITH L-VIZ ================");
    println!(
        "Failed in both l-viz and t-viz:       {}",
        failed_in_both.len()
    );
    println!(
        "Failed in l-viz but passed in t-viz:   {}",
        failed_in_lviz_only.len()
    );
    println!(
        "Failed in t-viz but passed in l-viz:   {} (HIDDEN ERRORS)",
        failed_in_tviz_only.len()
    );
    println!("=======================================================");

    if !failed_in_tviz_only.is_empty() {
        println!("\n--- HIDDEN ERRORS (passed l-viz, failed t-viz) ---");
        for name in &failed_in_tviz_only {
            let err = &t_viz_failed[*name];
            println!("  FAIL: {name} => {err}");
        }
    }

    if !failed_in_lviz_only.is_empty() {
        println!("\n--- In l-viz failed list but passed t-viz ---");
        for name in &failed_in_lviz_only {
            println!("  OK in t-viz: {name}");
        }
    }

    // Save JSON comparison report
    let comparison_report = serde_json::json!({
        "total_presets": total_presets,
        "tviz_compiled_and_rendered": compiled_and_rendered,
        "tviz_failed_count": t_viz_failed.len(),
        "lviz_failed_count": l_viz_failed.len(),
        "failed_in_both_count": failed_in_both.len(),
        "failed_in_tviz_only_count": failed_in_tviz_only.len(),
        "failed_in_lviz_only_count": failed_in_lviz_only.len(),
        "failed_in_tviz_only": failed_in_tviz_only,
        "failed_in_lviz_only": failed_in_lviz_only,
        "tviz_failures": t_viz_failed,
    });
    let report_out = Path::new("target/milk-tviz-comparison-report.json");
    if let Ok(json_str) = serde_json::to_string_pretty(&comparison_report) {
        let _ = std::fs::create_dir_all("target");
        let _ = std::fs::write(report_out, json_str);
        println!("\nWrote comparison report to {}", report_out.display());
    }
}
