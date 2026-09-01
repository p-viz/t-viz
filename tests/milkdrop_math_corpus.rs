//! MilkDrop CPU equation engine corpus gate: parse every `.milk` preset in
//! `presets/milk/testing/` (if present) through the app parser and drive the
//! migrated l-viz MathEngine for 10 frames each, asserting no panics/errors.
//!
//! Ported from the original `math_engine.rs::test_milk_2077_crash` when the
//! engine cluster moved into `l-viz/crates/milkdrop-engine`.

use std::path::Path;

#[test]
fn milkdrop_math_corpus_smoke() {
    let dir = Path::new("presets/milk/testing");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return; // corpus not present on this machine
    };
    let mut parsed = 0;
    let mut errors: Vec<(String, String)> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("milk") {
            continue;
        }
        let preset = match t_viz::shaders::parse_milk_file(&path) {
            Ok(p) => p,
            Err(e) => {
                errors.push((path.display().to_string(), e));
                continue;
            }
        };
        let mut params = preset.params.clone();
        for (k, v) in &preset.q_vars {
            params.insert(k.clone(), *v);
        }
        let mut engine = l_viz::MathEngine::new(
            &preset.per_frame_init_eqs,
            &preset.per_frame_eqs,
            &preset.per_vertex_eqs,
            &preset.custom_wave_init_eqs,
            &preset.custom_wave_per_frame_eqs,
            &preset.custom_wave_per_point_eqs,
            &preset.custom_shape_init_eqs,
            &preset.custom_shape_per_frame_eqs,
            params,
        );
        let features = l_viz::EngineAudio {
            bass_rel: 1.2,
            mid_rel: 1.1,
            treble_rel: 1.3,
            bass_att: 1.2,
            mid_att: 1.1,
            treble_att: 1.3,
            ..Default::default()
        };

        for frame in 0..10 {
            engine.run_per_frame(&features, frame as f32 * 0.016, 0.016, (800, 600));
            let mut vertices = Vec::new();
            let mut draw_calls = Vec::new();
            engine.evaluate_custom_geometry(&features, &mut vertices, &mut draw_calls);
        }
        parsed += 1;
    }

    if parsed == 0 && errors.is_empty() {
        return;
    }
    for (name, reason) in &errors {
        eprintln!("MilkDrop math engine FAIL: {} -> {}", name, reason);
    }
    assert!(
        errors.is_empty(),
        "{} MilkDrop preset(s) failed math engine evaluation",
        errors.len()
    );
}
