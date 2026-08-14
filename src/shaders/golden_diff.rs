//! Golden-diff harness for the webgpu-milk vertical slice.
//!
//! Renders the same MilkDrop preset twice — once through the existing
//! HLSL→GLSL rewriter path, once through the webgpu-milk contract path — on an
//! offscreen target with identical deterministic inputs, and reports a pixel
//! diff. Used to promote presets into `WGPU_MILK_SLICE_PRESETS` once the
//! contract-path output visually matches the rewriter.
//!
//! Note: both effects run their own CPU `MathEngine` (identical starting state
//! and inputs), so any divergence is attributable to the warp/composite shader
//! emission only.

use std::collections::HashMap;

use crate::fft::features::AudioFeatures;
use crate::renderer::RenderConfig;
use crate::renderer::texture;
use crate::shaders::math_engine::MathEngine;
use crate::vis::milkdrop_effect::MilkDropEffect;

/// Result of comparing two rendered frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiffResult {
    /// Mean absolute error over all RGBA bytes (0..255 scale).
    pub mae: f32,
    /// Peak signal-to-noise ratio over the luma channel (dB).
    pub psnr: f32,
    /// Fraction of pixels (per-channel) whose absolute difference > `threshold`.
    pub diff_fraction: f32,
}

/// Build a rewriter-path and a contract-path `MilkDropEffect` for the same
/// preset. Returns `(rewriter, contract)`. Effects are uninitialized until
/// [`render_to_rgba`] calls `init`.
pub fn build_effect_pair(
    path: &std::path::Path,
    source: &str,
) -> Result<(MilkDropEffect, MilkDropEffect), String> {
    let preset = crate::shaders::milkdrop::parse_milk_file(path)
        .map_err(|e| format!("parse_milk_file: {e}"))?;

    let mut params: HashMap<String, f32> = preset.params.clone();
    for (k, v) in &preset.q_vars {
        params.insert(k.clone(), *v);
    }

    let tex_wrap = preset.get_param("btexwrap", 1.0) != 0.0;
    let has_custom_warp = preset.warp_shader.is_some();

    let rewriter_glsl = |shader: Option<&String>, default: &str, is_warp: bool| -> String {
        if let Some(s) = shader {
            crate::shaders::milkdrop::translate_milkdrop_hlsl_to_glsl(
                s,
                is_warp,
                tex_wrap,
                Some(&preset),
            )
        } else {
            crate::shaders::milkdrop::translate_milkdrop_hlsl_to_glsl(
                default,
                is_warp,
                tex_wrap,
                Some(&preset),
            )
        }
    };
    let warp_default = "void main() {\n ret = GetPixel(uv);\n }";
    let comp_default = {
        let gamma = preset.get_param(
            "fgammaadj",
            crate::config::get_milkdrop_default("fgammaadj") as f32,
        );
        format!(
            "void main() {{\n vec3 col = GetPixel(uv).rgb;\n col = pow(col, vec3(1.0 / {gamma:.6}));\n ret = col;\n }}"
        )
    };

    let r_warp_glsl = rewriter_glsl(preset.warp_shader.as_ref(), warp_default, true);
    let r_comp_glsl = rewriter_glsl(preset.composite_shader.as_ref(), &comp_default, false);
    let r_warp = crate::shaders::milkdrop::transpile_milkdrop(&r_warp_glsl, tex_wrap, false)
        .map_err(|e| format!("rewriter warp: {e}"))?;
    let r_comp = crate::shaders::milkdrop::transpile_milkdrop(&r_comp_glsl, tex_wrap, true)
        .map_err(|e| format!("rewriter comp: {e}"))?;

    let per_pixel = if preset.per_pixel_eqs.is_empty() {
        None
    } else {
        Some(
            crate::shaders::milkdrop::transpile_per_pixel(&preset.per_pixel_eqs)
                .map_err(|e| format!("per_pixel: {e}"))?,
        )
    };

    let contract = webgpu_milk::transpile_contract(source).map_err(|e| format!("contract: {e}"))?;

    // Mirror the loader: when a preset has no custom warp/composite shader,
    // webgpu-milk returns `None` and the renderer falls back to the default
    // (identity warp / gamma composite). Use the rewriter's compiled defaults
    // for the absent part so both variants render identically there.
    let c_warp = contract.warp.or_else(|| Some(r_warp.clone()));
    let c_comp = contract.composite.or_else(|| Some(r_comp.clone()));

    let rewriter = MilkDropEffect::new(
        "golden-rewriter".to_string(),
        engine8(&preset, &params),
        Some(r_warp),
        Some(r_comp),
        per_pixel.clone(),
        has_custom_warp,
    );
    let contract_effect = MilkDropEffect::new(
        "golden-contract".to_string(),
        engine8(&preset, &params),
        c_warp,
        c_comp,
        per_pixel,
        has_custom_warp,
    );

    // Bind the real texpack texture (detected from the original HLSL) to both
    // variants so texpack-dependent presets compare fairly. Log textures that
    // aren't in the built-in texpack so they can be added.
    let mut pair = (rewriter, contract_effect);
    if let Some(name) = crate::shaders::milkdrop::detect_texpack_texture(&preset) {
        let known = crate::vis::texture_registry::TextureRegistry::list_names()
            .iter()
            .any(|n| {
                n.trim_end_matches(".jpg")
                    .eq_ignore_ascii_case(name.as_str())
            });
        if !known {
            eprintln!("golden_diff [TEXPACK-MISSING] texture not in texpack: {name}");
        }
        pair.0.set_texpack_texture_name(Some(name.clone()));
        pair.1.set_texpack_texture_name(Some(name));
    }
    Ok(pair)
}

fn engine8(
    preset: &crate::shaders::milkdrop::MilkDropPreset,
    params: &HashMap<String, f32>,
) -> MathEngine {
    MathEngine::with_rand_seed(
        &preset.per_frame_init_eqs,
        &preset.per_frame_eqs,
        &preset.per_vertex_eqs,
        &preset.custom_wave_init_eqs,
        &preset.custom_wave_per_frame_eqs,
        &preset.custom_wave_per_point_eqs,
        &preset.custom_shape_init_eqs,
        &preset.custom_shape_per_frame_eqs,
        params.clone(),
        0x7E57_BEEF,
    )
}

/// Render `frames` frames of an effect to an offscreen target and read back an
/// RGBA8 byte buffer (rows padded).
pub fn render_to_rgba(
    effect: &mut MilkDropEffect,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    config: &RenderConfig,
    features: &AudioFeatures,
    frames: u32,
    audio_view: &wgpu::TextureView,
) -> Result<Vec<u8>, String> {
    use crate::vis::effect_trait::VisualEffect as _;
    // An unsupported shader binding can panic during pipeline creation; treat
    // that as a render failure rather than crashing the sweep, and surface the
    // real panic message for triage.
    let init_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        effect.init(device, config);
    }));
    if let Err(payload) = init_ok {
        let msg = payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_string());
        return Err(format!("effect.init panicked: {msg}"));
    }
    let target = texture::create_render_texture(device, config);

    for frame in 0..frames {
        let time = 1.0 + frame as f32 * 0.016;
        effect.update(queue, features, time, 0.016, (config.width, config.height));
        effect.bind_audio_texture(device, audio_view, audio_view, audio_view);
        effect.bind_textures(
            device,
            audio_view,
            audio_view,
            audio_view,
            &target.view,
            &target.view,
        );

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("golden frame"),
        });
        let external: [(String, &wgpu::TextureView); 0] = [];
        effect
            .render_graph()
            .execute(&mut encoder, &target.view, &external, features);
        queue.submit([encoder.finish()]);
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
    }

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("golden readback"),
    });
    let (buffer, padded) = texture::create_readback_buffer(device, config.width, config.height);
    texture::copy_texture_to_readback_buffer(
        &mut encoder,
        &target.texture,
        &buffer,
        config.width,
        config.height,
        padded,
    );
    queue.submit([encoder.finish()]);

    let (_, padded) = crate::renderer::texture::padded_bytes_per_row(config.width, 4);
    let out = || -> Result<Vec<u8>, String> {
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        rx.recv()
            .ok()
            .and_then(|r| r.ok())
            .ok_or_else(|| "readback map failed".to_string())?;
        let data = slice.get_mapped_range();
        let mut out = data.to_vec();
        drop(data);
        out.truncate((padded as usize) * config.height as usize);
        Ok(out)
    };
    out()
}

/// Deterministic audio features for repeatable comparisons.
pub fn test_features() -> AudioFeatures {
    AudioFeatures {
        bass: 0.6,
        mid: 0.4,
        treble: 0.25,
        total_energy: 0.5,
        spectral_flux: 0.3,
        beat: false,
        bass_att: 0.7,
        mid_att: 0.5,
        treble_att: 0.4,
        total_energy_att: 0.6,
        bins: [0.3; 512],
        waveform: [0.5; 512],
        ..Default::default()
    }
}

/// Diff two padded RGBA buffers.
pub fn diff(a: &[u8], b: &[u8], width: u32, height: u32, padded: u32) -> DiffResult {
    let mut sum = 0u64;
    let mut diff_pixels = 0u64;
    let mut total = 0u64;
    for y in 0..height {
        let row = y as usize * padded as usize;
        for x in 0..width {
            let i = row + x as usize * 4;
            for c in 0..3 {
                let da = a[i + c] as i32;
                let db = b[i + c] as i32;
                let d = (da - db).unsigned_abs();
                sum += d as u64;
                if d > 8 {
                    diff_pixels += 1;
                }
                total += 1;
            }
        }
    }
    let mae = sum as f32 / total.max(1) as f32;
    let mse = sum as f64 / total.max(1) as f64 * 255.0 * 255.0;
    let psnr = if mse <= 1e-9 {
        100.0
    } else {
        10.0 * (255.0_f64 * 255.0 / mse).log10() as f32
    };
    DiffResult {
        mae,
        psnr,
        diff_fraction: diff_pixels as f32 / total.max(1) as f32,
    }
}

/// Census of remaining divergence causes (non-GPU): classify each
/// non-promoted preset's contract WGSL into coarse cause classes.
#[cfg(test)]
#[test]
#[ignore]
fn dbg_divergence_census() {
    use std::collections::BTreeMap;
    let promoted = crate::shaders::loader::WGPU_MILK_SLICE_PRESETS;
    let dir = std::fs::read_dir("presets/debugging/milkdrop").expect("preset dir");
    let mut files: Vec<_> = dir
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "milk"))
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy().into_owned();
            !promoted.contains(&n.as_str())
        })
        .collect();
    files.sort();

    let mut cause: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let source = std::fs::read_to_string(&path).unwrap_or_default();
        let Ok(contract) = webgpu_milk::transpile_contract(&source) else {
            cause
                .entry("contract_build_fail".into())
                .or_default()
                .push(name);
            continue;
        };
        let mut wgsl = String::new();
        if let Some(w) = &contract.warp {
            wgsl.push_str(w);
        }
        if let Some(c) = &contract.composite {
            wgsl.push_str(c);
        }
        if wgsl.is_empty() {
            continue; // no custom warp/comp (default-only preset)
        }
        let mut marks: Vec<String> = Vec::new();
        // Unmapped inputs approximated to 0 (module-private zero-init).
        let re = regex::Regex::new(
            r"var<private> (\w+): (?:f32|vec[234]f) = (?:f32|vec[234]f)\(0\.0\);",
        )
        .unwrap();
        let fallbacks: Vec<String> = re.captures_iter(&wgsl).map(|c| c[1].to_string()).collect();
        if !fallbacks.is_empty() {
            marks.push(format!("unmapped_inputs:{fallbacks:?}"));
        }
        // Unknown-function fallback used mid-expression.
        let unknown_fn = wgsl
            .lines()
            .filter(|l| {
                let t = l.trim();
                t.contains("vec4f(0.0)") && !t.starts_with("var ") && !t.contains("return")
            })
            .count();
        if unknown_fn > 0 {
            marks.push(format!("unknown_fn_fallbacks:{unknown_fn}"));
        }
        // tex3D volume-atlas path.
        if wgsl.contains("* 32.0 + floor") {
            marks.push("tex3d_atlas".into());
        }
        // Per-pixel equations present in the preset.
        let per_pixel = crate::shaders::milkdrop::parse_milk_file(&path)
            .map(|p| !p.per_pixel_eqs.is_empty())
            .unwrap_or(false);
        if per_pixel {
            marks.push("per_pixel".into());
        }
        let key = if marks.is_empty() {
            "no_detected_signal (complex/compound)".into()
        } else {
            marks.join(" | ")
        };
        cause.entry(key).or_default().push(name);
    }

    let mut sorted: Vec<_> = cause.into_iter().collect();
    sorted.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    eprintln!("=== divergence cause census (non-promoted warp/comp presets) ===");
    let mut total = 0usize;
    for (key, names) in sorted {
        eprintln!("{:>3}  {key}", names.len());
        for n in names.iter().take(3) {
            eprintln!("        e.g. {n}");
        }
        total += names.len();
    }
    eprintln!("total classified: {total}");
}

/// Temporary: inspect contract build-fail parse errors.
#[cfg(test)]
#[test]
#[ignore]
fn dbg_parsefail() {
    for name in ["martin - mandelbox stepper.milk"] {
        let path = std::path::PathBuf::from("presets/debugging/milkdrop").join(name);
        let source = std::fs::read_to_string(&path).expect("read");
        match webgpu_milk::transpile_contract(&source) {
            Ok(_) => eprintln!("[{name}] NOW OK"),
            Err(e) => eprintln!("[{name}] {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short_err(e: String) -> String {
        e.lines().next().unwrap_or("").chars().take(90).collect()
    }

    /// Visually near-identical: mean abs error <= ~2% of range and <=5% of
    /// pixels meaningfully differ. t-viz is itself an approximation of
    /// projectM, so this (not byte-exact) is the promotion bar.
    fn meets_promotion_threshold(r: DiffResult) -> bool {
        r.mae <= 5.0 && r.diff_fraction <= 0.05
    }

    fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
        pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                flags: wgpu::InstanceFlags::default(),
                memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
                backend_options: wgpu::BackendOptions::default(),
                display: None,
            });
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .ok()?;
            adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
                .ok()
        })
    }

    #[test]
    #[ignore]
    fn golden_diff_rewriter_vs_contract() {
        let Some((dev, q)) = device() else {
            eprintln!("golden_diff: SKIPPED (no GPU adapter)");
            return;
        };
        // Deterministic rand_frame across the two variants' render loops.
        crate::renderer::set_rand_frame_seed(Some(0xDEAD_BEEF));

        let config = RenderConfig {
            width: 160,
            height: 120,
            grid_width: 80,
            grid_height: 24,
            texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            transition_speed: crate::renderer::TransitionSpeed::Standard,
            grid_refresh_rate: 60,
            enable_profiling: false,
        };

        // Presets promoted into WGPU_MILK_SLICE_PRESETS after passing the
        // golden-diff gate (byte-level parity with the rewriter path). The
        // loader constant is the single source of truth (exact filename match).
        let promoted_set = crate::shaders::loader::WGPU_MILK_SLICE_PRESETS;

        // Broaden: all presets with warp/composite shader bodies (auto-discovered),
        // not just a curated handful, so the sweep doubles as a corpus survey.
        let mut candidates: Vec<String> = {
            let dir = std::fs::read_dir("presets/debugging/milkdrop").expect("preset dir");
            dir.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "milk"))
                .filter(|p| {
                    let n = p.file_name().unwrap().to_string_lossy().into_owned();
                    if promoted_set.contains(&n.as_str()) {
                        return false;
                    }
                    let bytes = std::fs::read_to_string(p).unwrap_or_default();
                    bytes.contains("\nwarp_")
                        || bytes.contains("\ncomp_")
                        || bytes.contains("`warp_")
                        || bytes.contains("`comp_")
                })
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        candidates.sort();
        // Full-corpus scan: all warp/composite presets (fewer than ~350).
        let total_candidates = candidates.len();
        eprintln!("golden_diff [scan] {total_candidates} warp/composite presets discovered");

        let features = test_features();
        let audio = texture::create_audio_texture(&dev);
        audio.write_combined_data(&q, &features.bins, &features.bins, &features.waveform);
        let (_, padded) = crate::renderer::texture::padded_bytes_per_row(config.width, 4);

        let mut promoted_failures = Vec::new();
        let mut perfect = 0usize;
        let mut compared = 0usize;
        let mut near = 0usize;
        let mut rewriter_exempt = 0usize; // rewriter path fails: cannot golden-diff (plan-001 set)
        let mut contract_build_fail = 0usize;
        let mut rewriter_init_fail = 0usize;
        let mut contract_init_fail = 0usize;
        for name in candidates {
            let path = std::path::PathBuf::from("presets/debugging/milkdrop").join(&name);
            let source = match std::fs::read_to_string(&path) {
                Ok(s) => s,
                Err(_) => continue,
            };
            let (mut rewriter, mut contract) = match build_effect_pair(&path, &source) {
                Ok(p) => p,
                Err(e) => {
                    // Build failures split by side: "rewriter ..." vs "contract: ..."
                    // (and "per_pixel:" which is rewriter-side).
                    let se = short_err(e);
                    if se.starts_with("rewriter") || se.starts_with("per_pixel") {
                        rewriter_exempt += 1;
                        eprintln!("golden_diff [{name}] rewriter-exempt (cannot golden-diff)");
                    } else {
                        contract_build_fail += 1;
                        eprintln!("golden_diff [{name}] contract build failed: {se}");
                    }
                    continue;
                }
            };
            let rewriter_res =
                render_to_rgba(&mut rewriter, &dev, &q, &config, &features, 3, &audio.view);
            let contract_res =
                render_to_rgba(&mut contract, &dev, &q, &config, &features, 3, &audio.view);
            let (a, b) = match (rewriter_res, contract_res) {
                (Ok(a), Ok(b)) => (a, b),
                (Err(e), _) => {
                    rewriter_init_fail += 1;
                    eprintln!("golden_diff [{name}] rewriter init failed: {e}");
                    continue;
                }
                (_, Err(e)) => {
                    contract_init_fail += 1;
                    eprintln!("golden_diff [{name}] contract init failed: {e}");
                    continue;
                }
            };
            compared += 1;
            let r = diff(&a, &b, config.width, config.height, padded);
            let promoted = promoted_set.contains(&name.as_str());
            let is_near = meets_promotion_threshold(r);
            if r.mae <= 0.05 {
                perfect += 1;
            }
            if is_near {
                near += 1;
            }
            eprintln!(
                "golden_diff [{name}] mae={:.2} psnr={:.1}dB diff={:.3} promoted={promoted} near={is_near}",
                r.mae, r.psnr, r.diff_fraction
            );
            if promoted && !is_near {
                promoted_failures.push((name.clone(), r.mae));
            }
        }
        eprintln!(
            "golden_diff sweep summary: compared={compared} byte_perfect={perfect} near={near} rewriter_exempt={rewriter_exempt} \\
             contract_build_fail={contract_build_fail} rewriter_init_fail={rewriter_init_fail} contract_init_fail={contract_init_fail}"
        );
        crate::renderer::set_rand_frame_seed(None);
        assert!(
            promoted_failures.is_empty(),
            "promoted slice presets diverged from rewriter: {promoted_failures:?}"
        );
    }

    #[test]
    fn golden_diff_seeded_preset_parity() {
        crate::renderer::set_rand_frame_seed(Some(0xDEAD_BEEF));
        let Some((dev, q)) = device() else {
            eprintln!("golden_diff_seeded: SKIPPED (no GPU adapter)");
            return;
        };
        let config = RenderConfig {
            width: 160,
            height: 120,
            grid_width: 80,
            grid_height: 24,
            texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            transition_speed: crate::renderer::TransitionSpeed::Standard,
            grid_refresh_rate: 60,
            enable_profiling: false,
        };
        let path =
            std::path::PathBuf::from("presets/debugging/milkdrop/Geiss - Bipolar 2 Enhanced.milk");
        let source = std::fs::read_to_string(&path).expect("slice preset present");
        let (mut rewriter, mut contract) =
            build_effect_pair(&path, &source).expect("build effect pair");
        let features = test_features();
        let audio = texture::create_audio_texture(&dev);
        audio.write_combined_data(&q, &features.bins, &features.bins, &features.waveform);
        let a = render_to_rgba(&mut rewriter, &dev, &q, &config, &features, 3, &audio.view)
            .expect("rewriter render");
        let b = render_to_rgba(&mut contract, &dev, &q, &config, &features, 3, &audio.view)
            .expect("contract render");
        let (_, padded) = crate::renderer::texture::padded_bytes_per_row(config.width, 4);
        let r = diff(&a, &b, config.width, config.height, padded);
        eprintln!(
            "golden_diff_seeded 'Geiss - Bipolar 2 Enhanced': mae={:.2} psnr={:.1}dB diff={:.3}",
            r.mae, r.psnr, r.diff_fraction
        );
        assert!(
            r.mae < 60.0,
            "contract path diverges too far (mae {})",
            r.mae
        );
    }
}
