use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Built-in MilkDrop texture-pack texture names. All map to `sampler_texpack`
/// in the GLSL preamble and to binding 22-23 in the GPU bind group. At preset
/// load time we scan the warp/comp/per_pixel sources for `sampler_<name>`
/// references and pick the first match; the corresponding texture is loaded
/// from the registry and bound to the texture-pack slot.
pub const TEXPACK_NAMES: &[&str] = &[
    "clouds",
    "clouds2",
    "cells",
    "onefish",
    "manyfish",
    "prayerwheel",
    "smalltiled_colors3",
    "smalltiled_electric_nebula",
    "smalltiled_ensign_meat",
    "smalltiled_lizard_scales",
    "fire_alpha",
    "fire_alpha3",
    "fire_alpha4",
    "fire_alpha5",
    "fire_alpha8",
    "fire_base",
    "fire_dis4",
    "fire_dis5",
    "sky",
    "sunrise",
    "heart",
    "kaite",
    "lichen",
    "moss1",
    "seaweed",
    "seaweed_ORIGINAL",
    "sin_lookup",
    "sinl",
    "ruin",
    "paper",
    "wrenches",
    "videoalpha",
    "grad",
    "grad2",
    "grad16",
    "colors",
    "colors7",
    "devboxb",
    "eyeball",
    "facade01",
    "pano_earth",
    "pano_earth_clouds",
    "pano_earth_night",
    "pano_earth_spec",
    "pano_starsmap",
    "bw3",
    "cartunemask1",
    "OctagonalRoach",
    "VITRIOL",
    "OIbeans1",
    "OIcafewall",
    "OIchess1",
    "OIcurved1",
    "OIcurved2",
    "OIcurved3",
    "OIcurved4",
    "OIkametanjo",
    "OIparallel1",
    "OIpoggendo",
    "PEcubes1",
    "PEcubesBW",
    "PElosang1",
    "PEpyramid1",
    "PEsticks1",
    "PEsticks2",
    "Image415",
    "AbalonyStosich",
    "Suff5",
    "suff5",
    "chloemall",
    "chloemallCornerMask",
    "colors3",
    "font1l",
    "grad3",
    "noise64",
    "pic",
    "plane",
    "portal1",
    "portal2",
    "rose",
    "shub1",
    "skull",
    "test",
    "winamp_woofer",
];

/// Scan the preset's warp/composite/per-pixel source strings for
/// `sampler_<name>` references that resolve to a built-in texture-pack name.
/// Returns the first match — most presets reference at most one texpack
/// texture per pass, and there's only one binding slot. Returns `None` if
/// no texpack texture is referenced (the bind group then falls back to the
/// dummy texture).
pub fn detect_texpack_texture(preset: &MilkDropPreset) -> Option<String> {
    let mut sources: Vec<&str> = Vec::new();
    if let Some(ref w) = preset.warp_shader {
        sources.push(w.as_str());
    }
    if let Some(ref c) = preset.composite_shader {
        sources.push(c.as_str());
    }
    // per_pixel_eqs are HLSL-style per-pixel math; we don't transpile them
    // through tex2D in the current path (per-pixel runs as a small fragment
    // shader with no texture pack references), so omit.

    for name in TEXPACK_NAMES {
        // Match `sampler_<name>` or `sampler_fw_<name>` or `sampler_fc_<name>` etc.
        // preceded by a word boundary so we don't catch e.g. `mysampler_lichen`.
        let pattern = format!(
            r"\bsampler(?:_fw|_fc|_bw|_bc|_pw|_pc)?_{}\b",
            regex::escape(name)
        );
        if let Ok(re) = regex::Regex::new(&pattern) {
            for source in &sources {
                if re.is_match(source) {
                    return Some((*name).to_string());
                }
            }
        }
    }
    None
}

/// Like [`detect_texpack_texture`] but takes the source strings directly.
/// Useful for callers that don't have a parsed preset (e.g. tests).
pub fn detect_texpack_texture_in_sources(sources: &[&str]) -> Option<String> {
    for name in TEXPACK_NAMES {
        let pattern = format!(
            r"\bsampler(?:_fw|_fc|_bw|_bc|_pw|_pc)?_{}\b",
            regex::escape(name)
        );
        if let Ok(re) = regex::Regex::new(&pattern) {
            for source in sources {
                if re.is_match(source) {
                    return Some((*name).to_string());
                }
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct MilkDropPreset {
    pub path: std::path::PathBuf,
    pub name: String,
    pub warp_shader: Option<String>,
    pub composite_shader: Option<String>,
    pub per_frame_init_eqs: Vec<String>,
    pub per_frame_eqs: Vec<String>,
    pub per_vertex_eqs: Vec<String>,
    /// Per-pixel equations (per_pixel_1, per_pixel_2, ...) — D-02.
    /// Split from per_vertex_eqs so per_pixel can run as a true
    /// fragment-shader pass instead of being evaluated against the
    /// 32x24 CPU warp grid. The AST is parsed lazily at effect compile
    /// time and transpiled to WGSL.
    pub per_pixel_eqs: Vec<String>,
    pub params: HashMap<String, f32>,
    pub q_vars: HashMap<String, f32>,
    pub raw: HashMap<String, String>,
    pub custom_wave_init_eqs: [Vec<String>; 4],
    pub custom_wave_per_frame_eqs: [Vec<String>; 4],
    pub custom_wave_per_point_eqs: [Vec<String>; 4],
    pub custom_shape_init_eqs: [Vec<String>; 4],
    pub custom_shape_per_frame_eqs: [Vec<String>; 4],
}

impl MilkDropPreset {
    pub fn get_param(&self, key: &str, default: f32) -> f32 {
        self.params.get(key).copied().unwrap_or(default)
    }

    pub fn get_q(&self, key: &str, default: f32) -> f32 {
        self.q_vars.get(key).copied().unwrap_or(default)
    }

    pub fn display_name(&self) -> &str {
        if !self.name.is_empty() {
            &self.name
        } else {
            "MilkDrop Preset"
        }
    }
}

pub fn parse_milk_file(path: &Path) -> Result<MilkDropPreset, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read .milk file {}: {}", path.display(), e))?;

    let mut preset = MilkDropPreset {
        path: path.to_path_buf(),
        name: String::new(),
        warp_shader: None,
        composite_shader: None,
        per_frame_init_eqs: Vec::new(),
        per_frame_eqs: Vec::new(),
        per_vertex_eqs: Vec::new(),
        per_pixel_eqs: Vec::new(),
        params: HashMap::new(),
        q_vars: HashMap::new(),
        raw: HashMap::new(),
        custom_wave_init_eqs: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        custom_wave_per_frame_eqs: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        custom_wave_per_point_eqs: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        custom_shape_init_eqs: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        custom_shape_per_frame_eqs: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
    };

    let mut current_section = String::new();
    let mut temp_per_frame_init = Vec::new();
    let mut temp_per_frame = Vec::new();
    let mut temp_per_vertex = Vec::new();
    let mut temp_per_pixel = Vec::new();
    let mut temp_wave_init = vec![Vec::new(); 4];
    let mut temp_wave_per_frame = vec![Vec::new(); 4];
    let mut temp_wave_per_point = vec![Vec::new(); 4];
    let mut temp_shape_init = vec![Vec::new(); 4];
    let mut temp_shape_per_frame = vec![Vec::new(); 4];

    let get_suffix_num = |key: &str| -> usize {
        if let Some(last_underscore) = key.rfind('_') {
            key[last_underscore + 1..].parse::<usize>().unwrap_or(0)
        } else {
            0
        }
    };

    let get_suffix_num_for_key = |key: &str| -> usize {
        let mut idx = key.len();
        while idx > 0 && key.as_bytes()[idx - 1].is_ascii_digit() {
            idx -= 1;
        }
        if idx < key.len() {
            key[idx..].parse::<usize>().unwrap_or(0)
        } else {
            0
        }
    };

    for line in content.lines() {
        let trimmed = line.trim();

        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') {
            continue;
        }

        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            current_section = trimmed[1..trimmed.len() - 1].to_string();
            continue;
        }

        if let Some(eq_pos) = trimmed.find('=') {
            let key = trimmed[..eq_pos].trim().to_lowercase();
            let value = trimmed[eq_pos + 1..].trim();

            if (key == "warp_name" || key == "composite_name") && preset.name.is_empty() {
                preset.name = value.to_string();
            }

            if key == "shader_body" {
                if current_section.contains("warp") {
                    preset.warp_shader = Some(value.to_string());
                } else if current_section.contains("composite") {
                    preset.composite_shader = Some(value.to_string());
                }
            }

            let is_wave_eq = key.starts_with("wave_")
                && (key.contains("_per_frame")
                    || key.contains("_per_point")
                    || key.contains("_init"));
            let is_shape_eq =
                key.starts_with("shape_") && (key.contains("_per_frame") || key.contains("_init"));

            if key.starts_with("per_frame_init_") {
                let num = get_suffix_num(&key);
                temp_per_frame_init.push((num, value.to_string()));
            } else if key.starts_with("per_frame_") {
                let num = get_suffix_num(&key);
                temp_per_frame.push((num, value.to_string()));
            } else if key.starts_with("per_vertex_") {
                let num = get_suffix_num(&key);
                temp_per_vertex.push((num, value.to_string()));
            } else if key.starts_with("per_pixel_") {
                // D-02: route per_pixel_* to a dedicated temp_per_pixel slot
                // so the equations become a true per-fragment-shader pass
                // (the AST is transpiled to WGSL and run on the GPU once
                // per pixel) instead of being evaluated on the CPU against
                // the per_vertex 32x24 grid.
                let num = get_suffix_num(&key);
                temp_per_pixel.push((num, value.to_string()));
            } else if is_wave_eq {
                if let Some(wave_idx_str) = key.split('_').nth(1)
                    && let Ok(wave_idx) = wave_idx_str.parse::<usize>()
                    && wave_idx < 4
                {
                    let num = get_suffix_num_for_key(&key);
                    if key.contains("_per_frame") {
                        temp_wave_per_frame[wave_idx].push((num, value.to_string()));
                    } else if key.contains("_per_point") {
                        temp_wave_per_point[wave_idx].push((num, value.to_string()));
                    } else if key.contains("_init") {
                        temp_wave_init[wave_idx].push((num, value.to_string()));
                    }
                }
            } else if is_shape_eq
                && let Some(shape_idx_str) = key.split('_').nth(1)
                && let Ok(shape_idx) = shape_idx_str.parse::<usize>()
                && shape_idx < 4
            {
                let num = get_suffix_num_for_key(&key);
                if key.contains("_per_frame") {
                    temp_shape_per_frame[shape_idx].push((num, value.to_string()));
                } else if key.contains("_init") {
                    temp_shape_init[shape_idx].push((num, value.to_string()));
                }
            }

            if key.starts_with('q')
                && key.len() <= 4
                && let Ok(val) = value.parse::<f32>()
            {
                let suffix = &key[1..];
                if suffix.chars().all(|c| c.is_ascii_digit()) {
                    preset.q_vars.entry(key.to_string()).or_insert(val);
                    continue;
                }
            }

            if let Ok(val) = value.parse::<f32>() {
                preset.params.entry(key.to_string()).or_insert(val);
            } else {
                preset
                    .raw
                    .entry(key.to_string())
                    .or_insert(value.to_string());
            }
        }
    }

    // Sort equations by their numerical index to ensure correct evaluation order
    temp_per_frame_init.sort_by_key(|item| item.0);
    temp_per_frame.sort_by_key(|item| item.0);
    temp_per_vertex.sort_by_key(|item| item.0);
    temp_per_pixel.sort_by_key(|item| item.0);

    preset.per_frame_init_eqs = temp_per_frame_init.into_iter().map(|item| item.1).collect();
    preset.per_frame_eqs = temp_per_frame.into_iter().map(|item| item.1).collect();
    preset.per_vertex_eqs = temp_per_vertex.into_iter().map(|item| item.1).collect();
    // D-02: per_pixel equations split from per_vertex routing. They are
    // joined into a single function body at effect compile time and run
    // on the GPU as a true per-fragment-shader pass.
    // Join continuation lines: if a per_pixel equation doesn't end with ';',
    // it's a continuation and should be joined with the next equation.
    let mut joined_per_pixel: Vec<String> = Vec::new();
    for (_idx, eq) in temp_per_pixel {
        let trimmed = eq.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        if let Some(last) = joined_per_pixel.last_mut()
            && !last.ends_with(';')
        {
            last.push_str(trimmed);
            continue;
        }
        joined_per_pixel.push(trimmed.to_string());
    }
    // Strip trailing semicolons (per_pixel equations already have them)
    let joined_per_pixel: Vec<String> = joined_per_pixel
        .into_iter()
        .map(|eq| eq.trim_end_matches(';').trim().to_string())
        .filter(|eq| !eq.is_empty())
        .collect();
    preset.per_pixel_eqs = joined_per_pixel;

    for i in 0..4 {
        temp_wave_init[i].sort_by_key(|item| item.0);
        preset.custom_wave_init_eqs[i] = temp_wave_init[i]
            .iter()
            .map(|item| item.1.clone())
            .collect();

        temp_wave_per_frame[i].sort_by_key(|item| item.0);
        preset.custom_wave_per_frame_eqs[i] = temp_wave_per_frame[i]
            .iter()
            .map(|item| item.1.clone())
            .collect();

        temp_wave_per_point[i].sort_by_key(|item| item.0);
        preset.custom_wave_per_point_eqs[i] = temp_wave_per_point[i]
            .iter()
            .map(|item| item.1.clone())
            .collect();

        temp_shape_init[i].sort_by_key(|item| item.0);
        preset.custom_shape_init_eqs[i] = temp_shape_init[i]
            .iter()
            .map(|item| item.1.clone())
            .collect();

        temp_shape_per_frame[i].sort_by_key(|item| item.0);
        preset.custom_shape_per_frame_eqs[i] = temp_shape_per_frame[i]
            .iter()
            .map(|item| item.1.clone())
            .collect();
    }

    // Reconstruct warp and composite shaders from raw key-values
    let mut warp_lines = Vec::new();
    let mut comp_lines = Vec::new();
    for (k, v) in &preset.raw {
        if k.starts_with("warp_") {
            let num = get_suffix_num(k);
            warp_lines.push((num, v.clone()));
        } else if k.starts_with("comp_") {
            let num = get_suffix_num(k);
            comp_lines.push((num, v.clone()));
        }
    }
    warp_lines.sort_by_key(|item| item.0);
    comp_lines.sort_by_key(|item| item.0);

    if !warp_lines.is_empty() {
        let mut full_warp = String::new();
        for (_, val) in warp_lines {
            let mut line = val.as_str();
            if line.starts_with('`') {
                line = &line[1..];
            }
            full_warp.push_str(line);
            full_warp.push('\n');
        }
        preset.warp_shader = Some(full_warp);
    }

    if !comp_lines.is_empty() {
        let mut full_comp = String::new();
        for (_, val) in comp_lines {
            let mut line = val.as_str();
            if line.starts_with('`') {
                line = &line[1..];
            }
            full_comp.push_str(line);
            full_comp.push('\n');
        }
        preset.composite_shader = Some(full_comp);
    }

    if preset.name.is_empty() {
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            preset.name = stem.to_string();
        } else {
            preset.name = "Unknown Preset".to_string();
        }
    }

    Ok(preset)
}

pub fn is_milk_content(content: &str) -> bool {
    content.lines().any(|line| {
        let t = line.trim();
        t.starts_with("[preset") && t.ends_with(']')
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fft::features::AudioFeatures;
    use crate::shaders::math_engine::MathEngine;
    use crate::vis::effect_trait::VisualEffect;
    use std::path::PathBuf;

    #[test]
    fn test_per_pixel_routing_split_from_per_vertex() {
        // D-02: per_pixel_* keys must route to a SEPARATE field from
        // per_vertex_* keys. This test parses a known preset that uses
        // per_pixel_* and verifies the new routing captures them, while
        // per_vertex_eqs (now containing only per_vertex_*) is empty.
        let path = Path::new("presets/debugging/milkdrop/MilkDrop2077.0001.milk");
        if !path.exists() {
            return;
        }
        let preset = parse_milk_file(path).expect("0001 should parse");
        assert!(
            !preset.per_pixel_eqs.is_empty(),
            "0001 should have non-empty per_pixel_eqs (it uses per_pixel_*), got: {:?}",
            preset.per_pixel_eqs,
        );
        // The per_pixel lines should be in numerical order (per_pixel_1 first).
        let first = &preset.per_pixel_eqs[0];
        assert!(
            first.contains("thresh"),
            "first per_pixel eq should reference `thresh`, got: {}",
            first,
        );
    }

    #[test]
    fn test_presets_without_per_pixel_have_empty_per_pixel_eqs() {
        // D-02: presets that don't use per_pixel_* must have an empty
        // per_pixel_eqs field (verifying the new routing does NOT collect
        // from per_vertex_* into the per_pixel slot).
        let path = Path::new("presets/debugging/milkdrop/MilkDrop2077.0005.milk");
        if !path.exists() {
            return;
        }
        let preset = parse_milk_file(path).expect("0005 should parse");
        assert!(
            preset.per_pixel_eqs.is_empty(),
            "0005 should have empty per_pixel_eqs (no per_pixel_* keys), got: {:?}",
            preset.per_pixel_eqs,
        );
    }

    // ── Phase 5: Texture pack detection tests ──

    #[test]
    fn test_detect_texpack_texture_basic() {
        // References sampler_lichen — should detect "lichen"
        let sources = &["ret = tex2D(sampler_lichen, uv_in) * 0.5;"];
        assert_eq!(
            detect_texpack_texture_in_sources(sources),
            Some("lichen".to_string())
        );
    }

    #[test]
    fn test_detect_texpack_texture_fw_alias() {
        // sampler_fw_<name> is also a known texpack alias
        let sources = &["ret = tex2D(sampler_fw_cells, uv_in);"];
        assert_eq!(
            detect_texpack_texture_in_sources(sources),
            Some("cells".to_string())
        );
    }

    #[test]
    fn test_detect_texpack_texture_no_match() {
        // sampler_main / sampler_noise_lq are NOT texpack names
        let sources = &["ret = tex2D(sampler_main, uv_in) + tex2D(sampler_noise_lq, uv_in * 0.1);"];
        assert_eq!(detect_texpack_texture_in_sources(sources), None);
    }

    #[test]
    fn test_detect_texpack_texture_word_boundary() {
        // Substring matches should NOT trigger — only word-boundary matches.
        // `sampler_my_lichen` contains `lichen` as a substring but not at
        // a word boundary, so detection should return None.
        let sources = &["float x = sampler_my_lichen(uv_in);"];
        assert_eq!(detect_texpack_texture_in_sources(sources), None);
    }

    #[test]
    fn test_milk_presets_compilation() {
        let dir = Path::new("presets/debugging/milkdrop");
        if !dir.exists() {
            return;
        }

        let log_dir = Path::new("presets/debugging/tests/milk_presets_compilation");
        let _ = std::fs::remove_dir_all(log_dir);
        let _ = std::fs::create_dir_all(log_dir);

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
            return;
        }
        let dev = device.as_ref().unwrap();
        let q = queue.as_ref().unwrap();

        let paths = std::fs::read_dir(dir).expect("Failed to read presets directory");
        let mut compiled_count = 0;
        let mut errors: Vec<(String, String)> = Vec::new();
        for entry in paths {
            let entry = entry.expect("Failed to read directory entry");
            let path = entry.path();
            let ext = path.extension().and_then(|s| s.to_str());

            if ext == Some("milk") {
                let mut shader_source = match crate::shaders::loader::read_shader_source(&path) {
                    Ok(s) => s,
                    Err(e) => {
                        errors.push((path.display().to_string(), format!("read: {}", e)));
                        continue;
                    }
                };

                let render_config = crate::renderer::RenderConfig {
                    width: 800,
                    height: 600,
                    grid_width: 80,
                    grid_height: 24,
                    texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    transition_speed: crate::renderer::TransitionSpeed::Standard,
                    grid_refresh_rate: 60,
                    enable_profiling: false,
                };

                let mut effect = match crate::shaders::loader::load_shader_as_effect(
                    &mut shader_source,
                    dev,
                    &render_config,
                ) {
                    Ok(e) => {
                        // Write compiled WGSL for debugging
                        let stem = path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("unknown");
                        if let Some(ref wgsl) = shader_source.cached_warp_wgsl {
                            let log_path = log_dir.join(format!("{}_warp.wgsl", stem));
                            let _ = std::fs::write(&log_path, wgsl);
                        }
                        if let Some(ref wgsl) = shader_source.cached_comp_wgsl {
                            let log_path = log_dir.join(format!("{}_comp.wgsl", stem));
                            let _ = std::fs::write(&log_path, wgsl);
                        }
                        if let Some(ref wgsl) = shader_source.cached_per_pixel_wgsl {
                            let log_path = log_dir.join(format!("{}_per_pixel.wgsl", stem));
                            let _ = std::fs::write(&log_path, wgsl);
                        }
                        e
                    }
                    Err(e) => {
                        errors.push((path.display().to_string(), format!("compile: {}", e)));
                        continue;
                    }
                };

                let features = crate::fft::features::AudioFeatures {
                    bins: [0.5; 512],
                    waveform: [0.5; 512],
                    ..Default::default()
                };

                effect.update(q, &features, 1.0, 0.016, (800, 600));

                let render_target =
                    crate::renderer::texture::create_render_texture(dev, &render_config);
                let intermediate_target =
                    crate::renderer::texture::create_render_texture(dev, &render_config);
                let mut encoder =
                    dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });

                let audio_texture = crate::renderer::texture::create_audio_texture(dev);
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
                // Surface bind group / pipeline validation errors that did
                // not fail at compile time (e.g. wrong texture format,
                // mismatched binding counts raised at GPU submit).
                let _ = dev.poll(wgpu::PollType::wait_indefinitely());
                compiled_count += 1;
            }
        }
        if compiled_count == 0 && errors.is_empty() {
            return;
        }
        for (name, reason) in &errors {
            eprintln!("MilkDrop preset FAIL: {} -> {}", name, reason);
        }
        // Write error log for failed presets
        if !errors.is_empty() {
            let error_log_path = log_dir.join("errors.log");
            let error_log: String = errors
                .iter()
                .map(|(name, reason)| format!("FAIL: {} -> {}\n", name, reason))
                .collect();
            let _ = std::fs::write(&error_log_path, &error_log);
        }
        assert!(
            errors.is_empty(),
            "{} MilkDrop preset(s) failed compilation",
            errors.len()
        );
    }

    // ── MilkDrop2077 integration tests (moved from tests/milkdrop_2077.rs) ──

    fn md_presets_dir() -> PathBuf {
        PathBuf::from("presets/debugging/milkdrop")
    }

    fn md_load_preset(name: &str) -> super::MilkDropPreset {
        let path = md_presets_dir().join(name);
        super::parse_milk_file(&path).unwrap_or_else(|e| panic!("parse {}: {}", path.display(), e))
    }

    fn md_build_engine(preset: &super::MilkDropPreset) -> MathEngine {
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

    fn md_audio_features() -> AudioFeatures {
        AudioFeatures {
            bass: 0.5,
            mid: 0.4,
            treble: 0.3,
            bass_att: 0.5,
            mid_att: 0.4,
            treble_att: 0.3,
            bass_rel: 0.5,
            mid_rel: 0.4,
            treble_rel: 0.3,
            bins: [0.5; 512],
            waveform: [0.5; 512],
            waveform_l: [0.5; 512],
            waveform_r: [0.5; 512],
            milkdrop_bins_l: [0.5; 512],
            milkdrop_bins_r: [0.5; 512],
            ..Default::default()
        }
    }

    #[test]
    fn milkdrop_2077_0001_parses_and_runs() {
        let dir = md_presets_dir();
        if !dir.join("MilkDrop2077.0001.milk").exists() {
            return;
        }
        let preset = md_load_preset("MilkDrop2077.0001.milk");
        assert!(preset.warp_shader.is_some(), "warp shader missing");
        assert!(
            preset.composite_shader.is_some(),
            "composite shader missing"
        );
        assert!(!preset.per_frame_eqs.is_empty(), "no per_frame equations");
        assert!(
            !preset.per_pixel_eqs.is_empty(),
            "no per_pixel equations (0001 should have per_pixel_*)"
        );
        assert!(
            preset.per_vertex_eqs.is_empty(),
            "0001 should have no per_vertex_* equations"
        );

        let mut engine = md_build_engine(&preset);
        let feats = md_audio_features();
        engine.run_per_frame(&feats, 1.0, 0.016, (800, 600));

        let q = engine.get_q_values();
        println!("0001 q1..q8 = {:?}", &q[..8]);
        let zoom = engine.get_param_float("zoom", 1.0);
        let warp = engine.get_param_float("warp", 0.0);
        let mv_r = engine.get_param_float("mv_r", 0.0);
        println!("0001 zoom={} warp={} mv_r={}", zoom, warp, mv_r);

        let mut verts = Vec::new();
        let mut draws = Vec::new();
        engine.evaluate_custom_geometry(&feats, &mut verts, &mut draws);

        let path = dir.join("MilkDrop2077.0001.milk");
        let source = std::fs::read_to_string(&path).expect("read preset");
        let contract = l_viz::transpile_contract(&source);
        assert!(
            contract.is_ok(),
            "l-viz contract transpile failed: {:?}",
            contract.err()
        );
        let c = contract.unwrap();
        assert!(c.warp.is_some(), "warp shader WGSL missing");
        assert!(c.composite.is_some(), "composite shader WGSL missing");
    }

    #[test]
    fn milkdrop_2077_0009_parses_and_runs() {
        let dir = md_presets_dir();
        if !dir.join("MilkDrop2077.0009.milk").exists() {
            return;
        }
        let preset = md_load_preset("MilkDrop2077.0009.milk");
        assert!(preset.warp_shader.is_some(), "warp shader missing");
        assert!(
            preset.composite_shader.is_some(),
            "composite shader missing"
        );
        let per_frame_init_count = preset.per_frame_init_eqs.len();
        let per_frame_count = preset.per_frame_eqs.len();
        assert!(
            per_frame_init_count > 0,
            "no per_frame_init equations (BPM detection setup)"
        );
        assert!(
            per_frame_count > 0,
            "no per_frame equations (BPM detection algorithm)"
        );

        let _ = (per_frame_init_count, per_frame_count);

        let mut engine = md_build_engine(&preset);
        let feats = md_audio_features();
        engine.run_per_frame(&feats, 1.0, 0.016, (800, 600));

        let q = engine.get_q_values();
        println!("0009 q1..q32 = {:?}", &q);

        let mut verts = Vec::new();
        let mut draws = Vec::new();
        engine.evaluate_custom_geometry(&feats, &mut verts, &mut draws);

        let path = dir.join("MilkDrop2077.0009.milk");
        let source = std::fs::read_to_string(&path).expect("read preset");
        let contract = l_viz::transpile_contract(&source);
        assert!(
            contract.is_ok(),
            "l-viz contract transpile failed: {:?}",
            contract.err()
        );
        let c = contract.unwrap();
        assert!(c.warp.is_some(), "warp shader WGSL missing");
        assert!(c.composite.is_some(), "composite shader WGSL missing");
    }

    #[test]
    fn test_per_pixel_contract_presets() {
        let dir = md_presets_dir();
        let target_presets = [
            "Telek - Spiral Tabletop (New and Improved!).milk",
            "yin - 080 - Dream Universe.milk",
            "baked - TraPped EnCounter.milk",
            "Fumbling_Foo & Flexi, Martin, Orb, Unchained - Harmony Nova v2a.milk",
            "EoS - ddg_phat_mix - Bitcore Tweak.milk",
            "shifter - pulsar.milk",
            "MilkDrop2077.0009.milk",
            "Flexi - predator-prey-spirals [stahlregens gelatine finish].milk",
            "yin - 340 - Under the sun (resonant consciousness 2005).milk",
            "Idiot - Tentacle Dreams.milk",
            "martin - sparky caleidoscope.milk",
            "yin - 160 - Controversial.milk",
            "yin - 170 - Take a deep breath.milk",
            "yin - 200 - The all seeing eye.milk",
            "yin - 220 - Enter the silence.milk",
            "Flexi + fiShbRaiN - operation fatcap II.milk",
            "Idiot & Rovastar - Harlequin Trapped In Marphet's Vortex 2.milk",
            "Idiot - What Shall Come.milk",
            "Idiot & Rovastar - Rainpainting (Cave Remix (Remix)).milk",
            "idiot - Nothing Yet - 03 - The worst of the pack.milk",
            "shifter - liquid circuitry.milk",
            "Idiot - Typomatic (Remix 2).milk",
            "idiot - Nucleus.milk",
            "yin - 191 - Temporal singularities.milk",
            "Rozzor and Idiot - Any Other Deep Rising.milk",
            "Zylot & Rovastar - Sully's Trip (The Worstest Mix).milk",
            "Idiot - What Is.milk",
            "Idiot - MOTIVATION!.milk",
            "yin - 190 - Temporal fluctuations.milk",
            "Flexi + Martin - dive.milk",
            "Idiot - Star Of Annon.milk",
            "idiot - Shadows of Annon.milk",
            "idiot - Dwarf of Annon (before the star).milk",
            "yin - 060 - PLU.milk",
            "Mstress & Juppy - Dancers In The Dark.milk",
            "Idiot - Tentacle Dreams (Remix).milk",
            "Rozzor + Idiot - Any Other Deep Rising.milk",
            "raron, martin + flexi - squatting.milk",
            "Mstress & Darius - Pursuing The Sunset.milk",
            "yin - 150 - Pap says there's no centrifugal.milk",
            "idiot - Waterfalls (remix2).milk",
            "MilkDrop2077.0006.milk",
            "yin - 010 - Symphonic innerverse.milk",
            "yin - 120 - Resonant consciousness.milk",
            "Goody - Ego Decontructor.milk",
            "Idiot - Subnormal Trance (Remix).milk",
            "Idiot & Che - Various Abstract Effects.milk",
            "idiot - Spectrum.milk",
            "Idiot & Zylot - Unhealthy Love (Idiot's STDs Mix).milk",
            "martin - mandelbox stepper.milk",
            "Geiss - Mandelbrot 9a4.milk",
            "Geiss - Mandelbrot 9c2.milk",
        ];

        for preset_name in &target_presets {
            let path = dir.join(preset_name);
            if !path.exists() {
                continue;
            }
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {preset_name}: {e}"));
            let contract = l_viz::transpile_contract(&source)
                .unwrap_or_else(|e| panic!("transpile_contract failed for {preset_name}: {e}"));

            if let Some(ref pp_wgsl) = contract.per_pixel {
                let module = naga::front::wgsl::parse_str(pp_wgsl)
                    .unwrap_or_else(|e| panic!("Naga WGSL parse error on per_pixel for {preset_name}:\n{pp_wgsl}\nError: {e:?}"));
                let mut validator = naga::valid::Validator::new(
                    naga::valid::ValidationFlags::all(),
                    naga::valid::Capabilities::all(),
                );
                validator
                    .validate(&module)
                    .unwrap_or_else(|e| panic!("Naga validation error on per_pixel for {preset_name}:\n{pp_wgsl}\nError: {e:?}"));
            }

            if let Some(ref warp_wgsl) = contract.warp {
                let module = naga::front::wgsl::parse_str(warp_wgsl)
                    .unwrap_or_else(|e| panic!("Naga WGSL parse error on warp for {preset_name}:\n{warp_wgsl}\nError: {e:?}"));
                let mut validator = naga::valid::Validator::new(
                    naga::valid::ValidationFlags::all(),
                    naga::valid::Capabilities::all(),
                );
                validator
                    .validate(&module)
                    .unwrap_or_else(|e| panic!("Naga validation error on warp for {preset_name}:\n{warp_wgsl}\nError: {e:?}"));
            }

            if let Some(ref comp_wgsl) = contract.composite {
                let module = naga::front::wgsl::parse_str(comp_wgsl)
                    .unwrap_or_else(|e| panic!("Naga WGSL parse error on comp for {preset_name}:\n{comp_wgsl}\nError: {e:?}"));
                let mut validator = naga::valid::Validator::new(
                    naga::valid::ValidationFlags::all(),
                    naga::valid::Capabilities::all(),
                );
                validator
                    .validate(&module)
                    .unwrap_or_else(|e| panic!("Naga validation error on comp for {preset_name}:\n{comp_wgsl}\nError: {e:?}"));
            }
        }
    }

    #[test]
    fn probe_0002_shapes_movement() {
        let dir = md_presets_dir();
        if !dir.join("MilkDrop2077.0002.milk").exists() {
            return;
        }
        let preset = md_load_preset("MilkDrop2077.0002.milk");
        let mut engine = md_build_engine(&preset);

        let mut feats_beat = md_audio_features();
        feats_beat.bass_rel = 1.5; // High bass to trigger above(bass, 1)

        let mut feats_normal = md_audio_features();
        feats_normal.bass_rel = 0.5;

        let mut positions = Vec::new();

        // Run multiple frames to simulate movement
        for frame in 0..10 {
            let feats = if frame % 2 == 0 {
                &feats_beat
            } else {
                &feats_normal
            };
            engine.run_per_frame(feats, frame as f32 * 0.016, 0.016, (800, 600));

            let mut verts = Vec::new();
            let mut draws = Vec::new();
            engine.evaluate_custom_geometry(feats, &mut verts, &mut draws);

            // Shape 0 should be generated. Let's record the position of the first vertex.
            if !verts.is_empty() {
                positions.push(verts[0].position);
            }
        }

        // Verify that we recorded positions
        assert!(!positions.is_empty(), "No shape vertices generated!");

        // Verify that the position changes across frames (i.e. not frozen in the corner)
        let first_pos = positions[0];
        let mut moved = false;
        for pos in &positions[1..] {
            if (pos[0] - first_pos[0]).abs() > 1e-6 || (pos[1] - first_pos[1]).abs() > 1e-6 {
                moved = true;
                break;
            }
        }
        assert!(
            moved,
            "Shape position did not change across frames! Frozen in corner? {:?}",
            positions
        );
    }

    #[test]
    fn milkdrop_2077_0007_parses_and_runs() {
        let dir = md_presets_dir();
        if !dir.join("MilkDrop2077.0007.milk").exists() {
            return;
        }
        let preset = md_load_preset("MilkDrop2077.0007.milk");
        let mut engine = md_build_engine(&preset);
        let feats = md_audio_features();
        engine.run_per_frame(&feats, 1.0, 0.016, (800, 600));

        let mut verts = Vec::new();
        let mut draws = Vec::new();
        engine.evaluate_custom_geometry(&feats, &mut verts, &mut draws);

        let wave_a = engine.get_param_float("wave_a", 1.0);
        assert_eq!(
            wave_a, 0.0,
            "wave_a should be set to 0.0 by per-frame equation"
        );

        let has_builtin_draw = draws.iter().any(|d| {
            d.pipeline_type == "line"
                || d.pipeline_type == "line_additive"
                || d.pipeline_type == "point"
                || d.pipeline_type == "point_additive"
        });
        assert!(
            !has_builtin_draw,
            "Preset 0007 should not render built-in waves since wave_a is 0.0"
        );
    }

    #[test]
    fn test_first_writer_wins() {
        use std::fs;
        let test_path = std::path::Path::new("temp_test_first_writer_wins.milk");
        let content = "[preset00]\n\
                       wavecode_0_r=1.0\n\
                       wavecode_0_r=0.0\n\
                       q1=5.0\n\
                       q1=10.0\n\
                       some_raw=first\n\
                       some_raw=second\n";
        fs::write(test_path, content).unwrap();
        let preset = super::parse_milk_file(test_path);
        let _ = fs::remove_file(test_path);

        let preset = preset.unwrap();
        assert_eq!(*preset.params.get("wavecode_0_r").unwrap(), 1.0);
        assert_eq!(*preset.q_vars.get("q1").unwrap(), 5.0);
        assert_eq!(preset.raw.get("some_raw").unwrap(), "first");
    }

    #[test]
    fn test_uat_presets_verification() {
        // 1. Verify 300-beatdetect-bassmidtreb.milk
        let preset_300_path =
            std::path::Path::new("presets/debugging/milkdrop/300-beatdetect-bassmidtreb.milk");
        if preset_300_path.exists() {
            let preset = super::parse_milk_file(preset_300_path).unwrap();

            // Assert first-writer-wins kept RGB colors instead of overwriting with Cyan
            assert_eq!(*preset.params.get("wavecode_0_r").unwrap(), 1.0);
            assert_eq!(*preset.params.get("wavecode_0_g").unwrap(), 0.0);
            assert_eq!(*preset.params.get("wavecode_0_b").unwrap(), 0.0);

            assert_eq!(*preset.params.get("wavecode_1_r").unwrap(), 0.0);
            assert_eq!(*preset.params.get("wavecode_1_g").unwrap(), 1.0);
            assert_eq!(*preset.params.get("wavecode_1_b").unwrap(), 0.0);

            assert_eq!(*preset.params.get("wavecode_2_r").unwrap(), 0.0);
            assert_eq!(*preset.params.get("wavecode_2_g").unwrap(), 0.0);
            assert_eq!(*preset.params.get("wavecode_2_b").unwrap(), 1.0);

            // Assert it does not have a custom warp shader (so default warp + video echo is used)
            assert!(preset.warp_shader.is_none());
        }

        // 2. Verify MilkDropEqualizer1OG.milk
        let preset_10g_path =
            std::path::Path::new("presets/debugging/milkdrop/MilkDropEqualizer1OG.milk");
        if preset_10g_path.exists() {
            let preset = super::parse_milk_file(preset_10g_path).unwrap();
            // Assert it has a custom warp shader (so it skips the video echo node)
            assert!(preset.warp_shader.is_some());
        }
    }
}
