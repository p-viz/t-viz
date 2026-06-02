//! Integration tests that exercise the full .milk parse + math-engine pipeline
//! for the MilkDrop2077 R-series presets, to identify any regressions in
//! parser coverage, equation evaluation, and shader translation.

use std::path::PathBuf;
use evalexpr::Context;
use evalexpr::ContextWithMutableVariables;
use t_viz::fft::features::AudioFeatures;
use t_viz::shaders::math_engine::MathEngine;
use t_viz::shaders::milkdrop::{
    parse_milk_file, translate_milkdrop_hlsl_to_glsl, transpile_milkdrop,
};

fn presets_dir() -> PathBuf {
    PathBuf::from("presets/milk")
}

fn load_preset(name: &str) -> t_viz::shaders::milkdrop::MilkDropPreset {
    let path = presets_dir().join(name);
    parse_milk_file(&path).unwrap_or_else(|e| panic!("parse {}: {}", path.display(), e))
}

fn build_engine(preset: &t_viz::shaders::milkdrop::MilkDropPreset) -> MathEngine {
    let mut params = preset.params.clone();
    for (k, v) in &preset.q_vars {
        params.insert(k.clone(), *v);
    }
    MathEngine::new(
        &preset.per_frame_init_eqs,
        &preset.per_frame_eqs,
        &preset.per_vertex_eqs,
        &preset.custom_wave_init_eqs,
        &preset.custom_wave_per_frame_eqs,
        &preset.custom_wave_per_point_eqs,
        &preset.custom_shape_init_eqs,
        &preset.custom_shape_per_frame_eqs,
        params,
    )
}

fn audio_features() -> AudioFeatures {
    let mut f = AudioFeatures::default();
    f.bass = 0.5; f.mid = 0.4; f.treble = 0.3;
    f.bass_att = 0.5; f.mid_att = 0.4; f.treble_att = 0.3;
    f.bass_rel = 0.5; f.mid_rel = 0.4; f.treble_rel = 0.3;
    for i in 0..512 {
        f.bins[i] = 0.5;
        f.waveform[i] = 0.5;
        f.waveform_l[i] = 0.5;
        f.waveform_r[i] = 0.5;
        f.milkdrop_bins_l[i] = 0.5;
        f.milkdrop_bins_r[i] = 0.5;
    }
    f
}

#[test]
fn milkdrop_2077_0001_parses_and_runs() {
    let preset = load_preset("MilkDrop2077.0001.milk");
    assert!(preset.warp_shader.is_some(), "warp shader missing");
    assert!(preset.composite_shader.is_some(), "composite shader missing");
    assert!(!preset.per_frame_eqs.is_empty(), "no per_frame equations");
    // D-02: 0001 uses per_pixel_* (not per_vertex_*). After the routing
    // split, per_pixel_eqs is the field that captures these equations
    // for the new GPU fragment-shader pass.
    assert!(!preset.per_pixel_eqs.is_empty(), "no per_pixel equations (0001 should have per_pixel_*)");
    assert!(preset.per_vertex_eqs.is_empty(), "0001 should have no per_vertex_* equations");

    let mut engine = build_engine(&preset);
    let feats = audio_features();
    engine.run_per_frame(&feats, 1.0, 0.016, (800, 600));

    let q = engine.get_q_values();
    println!("0001 q1..q8 = {:?}", &q[..8]);
    let zoom = engine.get_param_float("zoom", 1.0);
    let warp = engine.get_param_float("warp", 0.0);
    let mv_r = engine.get_param_float("mv_r", 0.0);
    println!("0001 zoom={} warp={} mv_r={}", zoom, warp, mv_r);

    // Sample 0 of wave 0 (disabled but equations still run) - just ensure evaluate runs
    let mut verts = Vec::new();
    let mut draws = Vec::new();
    engine.evaluate_custom_geometry(&feats, &mut verts, &mut draws);

    // Try transpiling the warp and comp shaders
    let tex_wrap = preset.get_param("btexwrap", 1.0) != 0.0;
    if let Some(ref w) = preset.warp_shader {
        let g = translate_milkdrop_hlsl_to_glsl(w, true, tex_wrap, Some(&preset));
        let r = transpile_milkdrop(&g, tex_wrap);
        assert!(r.is_ok(), "warp transpile failed: {:?}", r.err());
    }
    if let Some(ref c) = preset.composite_shader {
        let g = translate_milkdrop_hlsl_to_glsl(c, false, tex_wrap, Some(&preset));
        let r = transpile_milkdrop(&g, tex_wrap);
        assert!(r.is_ok(), "composite transpile failed: {:?}", r.err());
    }
}

#[test]
fn milkdrop_2077_0009_parses_and_runs() {
    let preset = load_preset("MilkDrop2077.0009.milk");
    assert!(preset.warp_shader.is_some(), "warp shader missing");
    assert!(preset.composite_shader.is_some(), "composite shader missing");
    let per_frame_init_count = preset.per_frame_init_eqs.len();
    let per_frame_count = preset.per_frame_eqs.len();
    assert!(per_frame_init_count > 0, "no per_frame_init equations (BPM detection setup)");
    assert!(per_frame_count > 0, "no per_frame equations (BPM detection algorithm)");

    // Use _counts for reporting; no assertion needed here
    let _ = (per_frame_init_count, per_frame_count);

    let mut engine = build_engine(&preset);
    let feats = audio_features();
    engine.run_per_frame(&feats, 1.0, 0.016, (800, 600));

    let q = engine.get_q_values();
    println!("0009 q1..q32 = {:?}", &q);

    let mut verts = Vec::new();
    let mut draws = Vec::new();
    engine.evaluate_custom_geometry(&feats, &mut verts, &mut draws);

    let tex_wrap = preset.get_param("btexwrap", 1.0) != 0.0;
    if let Some(ref w) = preset.warp_shader {
        let g = translate_milkdrop_hlsl_to_glsl(w, true, tex_wrap, Some(&preset));
        let r = transpile_milkdrop(&g, tex_wrap);
        std::fs::write("0009_warp_glsl.txt", &g).unwrap();
        if let Ok(ref wgsl) = r {
            std::fs::write("0009_warp_wgsl.txt", wgsl).unwrap();
        }
        assert!(r.is_ok(), "warp transpile failed: {:?}", r.err());
    }
    if let Some(ref c) = preset.composite_shader {
        let g = translate_milkdrop_hlsl_to_glsl(c, false, tex_wrap, Some(&preset));
        let r = transpile_milkdrop(&g, tex_wrap);
        std::fs::write("0009_comp_glsl.txt", &g).unwrap();
        if let Ok(ref wgsl) = r {
            std::fs::write("0009_comp_wgsl.txt", wgsl).unwrap();
        }
        assert!(r.is_ok(), "composite transpile failed: {:?}", r.err());
    }
}

#[test]
fn all_milk_presets_in_directory_parse() {
    let dir = presets_dir();
    let mut milk_files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("read presets/milk")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("milk"))
        .collect();
    milk_files.sort();
    assert!(!milk_files.is_empty());
    let mut parsed = 0;
    for path in &milk_files {
        let p = parse_milk_file(path).unwrap_or_else(|e| panic!("parse {}: {}", path.display(), e));
        let _ = p;
        parsed += 1;
    }
    println!("Parsed {} .milk files", parsed);
}

#[test]
fn probe_0001_features_used() {
    let preset = load_preset("MilkDrop2077.0001.milk");
    let mut pf_text = String::new();
    for s in &preset.per_frame_eqs { pf_text.push_str(s); pf_text.push('\n'); }
    for s in &preset.per_vertex_eqs { pf_text.push_str(s); pf_text.push('\n'); }
    for s in &preset.per_frame_init_eqs { pf_text.push_str(s); pf_text.push('\n'); }

    let checks: &[(&str, &str)] = &[
        ("loop()", "loop("),
        ("while()", "while("),
        ("megabuf", "megabuf"),
        ("gmegabuf", "gmegabuf"),
        ("pow()", "pow("),
        ("mod (%)", "%"),
        ("if()", "if("),
        ("above()", "above("),
        ("below()", "below("),
        ("equal()", "equal("),
        ("rand()", "rand("),
        ("bor/band/bnot", "bor("),
        ("bnot", "bnot("),
        ("bit shift", "shl("),
        ("hex literal", "$x"),
        ("$pi/$e/$phi", "$pi"),
        ("sqrt", "sqrt("),
        ("atan2", "atan2("),
        ("sqr", "sqr("),
    ];
    println!("0001 feature usage:");
    for (name, needle) in checks {
        let count = pf_text.matches(needle).count();
        if count > 0 { println!("  {} = {} hits", name, count); }
    }
    if let Some(ref w) = preset.warp_shader {
        println!("  warp shader ({} bytes)", w.len());
    }
    if let Some(ref c) = preset.composite_shader {
        println!("  comp shader  ({} bytes)", c.len());
    }
}

#[test]
fn probe_0009_features_used() {
    let preset = load_preset("MilkDrop2077.0009.milk");
    let mut pf_text = String::new();
    for s in &preset.per_frame_init_eqs { pf_text.push_str(s); pf_text.push('\n'); }
    for s in &preset.per_frame_eqs { pf_text.push_str(s); pf_text.push('\n'); }
    for s in &preset.per_vertex_eqs { pf_text.push_str(s); pf_text.push('\n'); }
    for v in &preset.custom_wave_per_point_eqs { for s in v { pf_text.push_str(s); pf_text.push('\n'); } }
    for v in &preset.custom_wave_per_frame_eqs { for s in v { pf_text.push_str(s); pf_text.push('\n'); } }
    for v in &preset.custom_wave_init_eqs { for s in v { pf_text.push_str(s); pf_text.push('\n'); } }

    let checks: &[(&str, &str)] = &[
        ("loop()", "loop("),
        ("while()", "while("),
        ("megabuf", "megabuf("),
        ("gmegabuf", "gmegabuf("),
        ("pow()", "pow("),
        ("mod (%)", "%"),
        ("if()", "if("),
        ("above()", "above("),
        ("below()", "below("),
        ("equal()", "equal("),
        ("rand()", "rand("),
        ("tan()", "tan("),
        ("abs()", "abs("),
        ("sqrt()", "sqrt("),
        ("atan2", "atan2("),
        ("hex literal", "$x"),
        ("$pi/$e", "$pi"),
        ("bor/band/bnot", "bor("),
        ("bnot", "bnot("),
        ("bit shift", "shl("),
        ("nested if/else", "if("),
        ("rand() call", "rand("),
    ];
    println!("0009 feature usage:");
    for (name, needle) in checks {
        let count = pf_text.matches(needle).count();
        if count > 0 { println!("  {} = {} hits", name, count); }
    }
    if let Some(ref w) = preset.warp_shader {
        println!("  warp shader ({} bytes)", w.len());
        // check warp shader features
        let wc: &[(&str, &str)] = &[
            ("GetBlur1/2/3", "GetBlur"),
            ("sampler_worms", "sampler_worms"),
            ("roam_cos", "roam_cos"),
            ("rand_frame", "rand_frame"),
            ("tex2D", "tex2D"),
            ("aspect.xy", "aspect.xy"),
            ("q10", "q10"),
            ("q25", "q25"),
        ];
        println!("  warp shader features:");
        for (name, needle) in wc {
            let count = w.matches(needle).count();
            if count > 0 { println!("    {} = {} hits", name, count); }
        }
    }
    if let Some(ref c) = preset.composite_shader {
        println!("  comp shader  ({} bytes)", c.len());
    }
}

#[test]
fn probe_loop_bug_0009() {
    // The 0009 preset's per_frame_init sets gmegabuf entries inside a `loop (200000, ...)` call.
    // With our current single-iteration loop impl, only index 0 is touched.
    // Check the actual gmegabuf state after per_frame_init runs.
    let preset = load_preset("MilkDrop2077.0009.milk");
    assert!(!preset.per_frame_init_eqs.is_empty());
    let _engine = build_engine(&preset);

    // Inspect the raw per_frame_init equations to see loop patterns
    println!("per_frame_init equations:");
    for (i, eq) in preset.per_frame_init_eqs.iter().enumerate() {
        let trimmed = eq.trim();
        if trimmed.contains("loop") || trimmed.contains("while") {
            println!("  [{}] {}", i, trimmed);
        }
    }
    println!("per_frame equations with loop/while:");
    for (i, eq) in preset.per_frame_eqs.iter().enumerate() {
        let trimmed = eq.trim();
        if trimmed.contains("loop") || trimmed.contains("while") {
            println!("  [{}] {}", i, trimmed);
        }
    }
}

#[test]
fn probe_0009_state_after_run() {
    let preset = load_preset("MilkDrop2077.0009.milk");
    let feats = audio_features();

    // Run a few frames
    for t in [0.1, 0.5, 1.0, 2.0, 5.0] {
        let mut engine = build_engine(&preset);
        engine.run_per_frame(&feats, t, 0.016, (800, 600));
        let q = engine.get_q_values();
        let nonfinite: Vec<(usize, f32)> = q.iter().enumerate().filter(|(_,v)| !v.is_finite()).map(|(i,v)|(i,*v)).collect();
        println!("t={} NaN/inf in q: {:?}", t, nonfinite);
    }
}

#[test]
fn milkdrop_2077_0007_parses_and_runs() {
    let preset = load_preset("MilkDrop2077.0007.milk");
    let mut engine = build_engine(&preset);
    let feats = audio_features();
    engine.run_per_frame(&feats, 1.0, 0.016, (800, 600));

    let mut verts = Vec::new();
    let mut draws = Vec::new();
    engine.evaluate_custom_geometry(&feats, &mut verts, &mut draws);

    let wave_a = engine.get_param_float("wave_a", 1.0);
    assert_eq!(wave_a, 0.0, "wave_a should be set to 0.0 by per-frame equation");

    let has_builtin_draw = draws.iter().any(|d| {
        d.pipeline_type == "line" || d.pipeline_type == "line_additive" ||
        d.pipeline_type == "point" || d.pipeline_type == "point_additive"
    });
    assert!(!has_builtin_draw, "Preset 0007 should not render built-in waves since wave_a is 0.0");
}

