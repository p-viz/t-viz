use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use super::transpile::{glsl_to_wgsl, postprocess_wgsl, preprocess_for_naga};

// ── Static regexes (compiled once per process lifetime) ──

static RE_VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*#\s*version\s+\d+\s*(core|es|compatibility)\s*\n?")
        .expect("RE_VERSION: valid GLSL version directive pattern")
});

// Phase 5: case-insensitive `tex2D` / `tex2d` rewriter regexes. Several
// .milk files (e.g. flexi - patternton, flexi, stahlregen + martin -
// indoctrinutrition) use lowercase `tex2d(...)` which the original
// (case-sensitive) regex missed, producing Naga parse errors
// `Unknown function 'tex2d'` at warp compile time. The replacement
// template is identical (lowercase `texture(...)`) — only the matching
// needs to be case-insensitive.
static RE_TEX2D_3: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\btex2D\s*\(\s*([^,()]+)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*\)")
        .expect("RE_TEX2D_3: valid tex2D 3-arg pattern")
});

static RE_TEX2D_2: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\btex2D\s*\(\s*([^,()]+)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*\)")
        .expect("RE_TEX2D_2: valid tex2D 2-arg pattern")
});

static RE_TEX2D_1: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\btex2D\s*\(\s*((?:[^()]+|\([^()]*\))*)\s*\)")
        .expect("RE_TEX2D_1: valid tex2D 1-arg pattern")
});

static RE_LOOKUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(GetBlur\d|GetPixel|tex2D)\s*(\((?:[^()]+|\([^()]*\))*\))")
        .expect("RE_LOOKUP: valid texture lookup pattern")
});

static RE_VAR_LOOKUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(uv|uv_orig|d_uv|uv2|my_uv)\b")
        .expect("RE_VAR_LOOKUP: valid uv variable pattern")
});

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
        let pattern = format!(r"\bsampler(?:_fw|_fc|_bw|_bc|_pw|_pc)?_{}\b", regex::escape(name));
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
        let pattern = format!(r"\bsampler(?:_fw|_fc|_bw|_bc|_pw|_pc)?_{}\b", regex::escape(name));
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

pub fn generate_milkdrop_preamble() -> String {
    let mut preamble = String::new();

    // Version directive and basic outputs
    preamble.push_str("#version 440 core\n");
    preamble.push_str("layout(location = 0) out vec4 fragColor;\n");
    preamble.push_str("layout(location = 0) in vec2 uv_in;\n");
    preamble.push_str("layout(location = 1) in vec2 uv_orig_in;\n\n");

    // AudioBlock anonymous uniform block (binding = 0)
    preamble.push_str("layout(binding = 0) uniform AudioBlock {\n");
    preamble.push_str("    float bass;\n");
    preamble.push_str("    float mid;\n");
    preamble.push_str("    float treble;\n");
    preamble.push_str("    float total_energy;\n");
    preamble.push_str("    float spectral_flux;\n");
    preamble.push_str("    int beat;\n");
    preamble.push_str("    float time;\n");
    preamble.push_str("    float delta_time;\n");
    preamble.push_str("    vec2 resolution;\n");
    preamble.push_str("    float bass_att;\n");
    preamble.push_str("    float mid_att;\n");
    preamble.push_str("    float treble_att;\n");
    preamble.push_str("    float total_energy_att;\n");
    preamble.push_str("    float iAudioLevel_x;\n");
    preamble.push_str("    float iAudioLevel_y;\n");
    preamble.push_str("    float iAudio_total;\n");
    preamble.push_str("    float iDate_x;\n");
    preamble.push_str("    float iDate_y;\n");
    preamble.push_str("    float iDate_z;\n");
    preamble.push_str("    float iDate_w;\n");
    preamble.push_str("    vec4 iChannelResolution[10];\n");
    preamble.push_str("    vec4 iMouse;\n");
    preamble.push_str("    int iMouseButton;\n");
    preamble.push_str("    float iSampleRate;\n");
    preamble.push_str("    vec2 _pad;\n");
    preamble.push_str("    vec4 rand_frame;\n");
    preamble.push_str("};\n\n");

    // FFT bin storage buffer (binding = 1) — 512 float frequency bins updated
    // per frame. Used by the default warp spectral ring shader.
    preamble.push_str("layout(binding = 1) buffer FFTBuffer {\n");
    preamble.push_str("    float bins[512];\n");
    preamble.push_str("};\n\n");

    // MilkDrop audio-related macros/aliases
    preamble.push_str("#define treb treble\n");
    preamble.push_str("#define vol total_energy\n");
    preamble.push_str("#define treb_att treble_att\n");
    preamble.push_str("#define vol_att total_energy_att\n\n");

    // MilkDropUniforms (binding = 25) — instance name `q_vars` so the GLSL
    // user code (post-rewriter) reads/writes fields as `q_vars.q1`..`q_vars.q32`.
    // This is the D-03 q-var refactor: the CPU math engine's q1..q32 state
    // and the GPU shader's q1..q32 storage share one source of truth via this
    // storage buffer (WGSL `var<storage, read_write>`). naga transpiles
    // GLSL `buffer` → WGSL `var<storage, read_write>` and GLSL `uniform` →
    // WGSL `var<uniform>` (read-only — which is why we MUST use `buffer` so
    // the user shader can assign to `q_vars.qN`).
    preamble.push_str("layout(binding = 25) buffer MilkDropUniforms {\n");

    // q1 to q32
    for i in 1..=32 {
        preamble.push_str(&format!("    float q{};\n", i));
    }

    // D-02 per-pixel system variables. Same field order as the WGSL
    // struct (milkdrop_template.wgsl.in) so the GLSL `buffer` block and
    // the WGSL `var<storage, read_write>` struct share the same layout.
    // The CPU per_frame sets these (via single write_buffer per frame),
    // the GPU per_pixel pass overwrites them, and the GPU warp pass
    // reads them — single source of truth, no stack-local copies.
    preamble.push_str("    float dx;\n");
    preamble.push_str("    float dy;\n");
    preamble.push_str("    float cx;\n");
    preamble.push_str("    float cy;\n");
    preamble.push_str("    float sx;\n");
    preamble.push_str("    float sy;\n");
    preamble.push_str("    float warp;\n");
    preamble.push_str("    float zoom;\n");
    preamble.push_str("    float rot;\n");

    preamble.push_str("} q_vars;\n\n");

    // Other per-frame MilkDrop uniforms defined as constants/macros
    preamble.push_str("#define progress 0.0\n");
    preamble.push_str("#define fps 60.0\n");
    preamble.push_str("#define frame 0\n");
    preamble.push_str(
        "#define aspect vec4(resolution.x / resolution.y, 1.0, 1.0, resolution.y / resolution.x)\n",
    );
    preamble.push_str("#define texsize vec4(resolution.y > 0.0 ? resolution.x * (1080.0 / resolution.y) : resolution.x, 1080.0, 1.0 / (resolution.y > 0.0 ? resolution.x * (1080.0 / resolution.y) : resolution.x), 1.0 / 1080.0)\n");
    preamble.push_str("#define slow_roam_cos vec4(cos(time*0.005), cos(time*0.005+1.256), cos(time*0.005+2.256), cos(time*0.005+3.256))\n");
    preamble.push_str("#define slow_roam_sin vec4(sin(time*0.005), sin(time*0.005+1.256), sin(time*0.005+2.256), sin(time*0.005+3.256))\n");
    preamble.push_str("#define roam_cos vec4(cos(time*0.3), cos(time*0.3+1.256), cos(time*0.3+2.256), cos(time*0.3+3.256))\n");
    preamble.push_str("#define roam_sin vec4(sin(time*0.3), sin(time*0.3+1.256), sin(time*0.3+2.256), sin(time*0.3+3.256))\n");
    // Phase 5 backlog: Originally defined as `vec4(0.0)` to match original
    // projectM's MilkDropUniforms layout (rand_preset was historically a vec4
    // describing random preset state). However, several presets in the
    // texture-loading test corpus use `rand_preset` in vec3 contexts (e.g.
    // `(0.5*rand_preset + 0.5*_qa.xyz)` where `_qa.xyz` is vec3), which
    // Naga 29 rejects with `vec4 + vec3` arithmetic errors. Changing to
    // `vec3(0.0)` lets Naga broadcast these expressions cleanly. The
    // Rovastar preset uses `rand_preset.x` / `.z` which still work as `vec3.x`
    // / `.z`. No regression in the main 471-preset suite.
    preamble.push_str("#define rand_preset vec3(0.0)\n");
    preamble.push_str("#define blur1_min 0.0\n");
    preamble.push_str("#define blur1_max 1.0\n");
    preamble.push_str("#define blur2_min 0.0\n");
    preamble.push_str("#define blur2_max 1.0\n");
    preamble.push_str("#define blur3_min 0.0\n");
    preamble.push_str("#define blur3_max 1.0\n\n");

    // HLSL math constants used by some MilkDrop presets (e.g. LuxXx, Rovastar).
    preamble.push_str("#define M_PI 3.14159265358979323846\n");
    preamble.push_str("#define M_PI_2 1.57079632679489661923\n");
    preamble.push_str("#define M_INV_PI_2 0.63661977236758134308\n\n");

    // HLSL rsqrt → GLSL inversesqrt (used by martin - tunnel race etc.)
    preamble.push_str("#define rsqrt(x) inversesqrt(x)\n");

    // Per-frame rotation scalar variables (rot_f1..rot_f8). In original
    // MilkDrop these are per-frame user variables that get set by per_frame
    // equations. Some presets (e.g. [dylan] cube in a room) reference them
    // directly in warp/comp shaders. Defined as 0.0 here; the CPU math
    // engine should update them from per_frame equations at runtime.
    for i in 1..=8 {
        preamble.push_str(&format!("#define rot_f{} 0.0\n", i));
    }

    // Noise sizes
    preamble.push_str("#define texsize_noise_lq vec4(256.0, 256.0, 1.0/256.0, 1.0/256.0)\n");
    preamble.push_str("#define texsize_noise_mq vec4(256.0, 256.0, 1.0/256.0, 1.0/256.0)\n");
    preamble.push_str("#define texsize_noise_hq vec4(256.0, 256.0, 1.0/256.0, 1.0/256.0)\n");
    preamble.push_str("#define texsize_noisevol_hq vec4(32.0, 32.0, 32.0, 1.0/32.0)\n");
    preamble.push_str("#define texsize_noisevol_lq vec4(16.0, 16.0, 16.0, 1.0/16.0)\n");

    // Rotation matrices
    let rot_prefixes = [
        "rot_s1",
        "rot_s2",
        "rot_s3",
        "rot_s4",
        "rot_d1",
        "rot_d2",
        "rot_d3",
        "rot_d4",
        "rot_f1",
        "rot_f2",
        "rot_f3",
        "rot_f4",
        "rot_vf1",
        "rot_vf2",
        "rot_vf3",
        "rot_vf4",
        "rot_uf1",
        "rot_uf2",
        "rot_uf3",
        "rot_uf4",
        "rot_rand1",
        "rot_rand2",
        "rot_rand3",
        "rot_rand4",
    ];
    for prefix in &rot_prefixes {
        for row in 1..=3 {
            preamble.push_str(&format!("#define {}_{} vec4(0.0)\n", prefix, row));
        }
    }

    // Grouped Q blocks (macros) — reference the named uniform block instance
    // `q_vars` so the expanded code reads as `q_vars.qN` (D-03 q-var refactor).
    preamble.push_str("#define _qa vec4(q_vars.q1, q_vars.q2, q_vars.q3, q_vars.q4)\n");
    preamble.push_str("#define _qb vec4(q_vars.q5, q_vars.q6, q_vars.q7, q_vars.q8)\n");
    preamble.push_str("#define _qc vec4(q_vars.q9, q_vars.q10, q_vars.q11, q_vars.q12)\n");
    preamble.push_str("#define _qd vec4(q_vars.q13, q_vars.q14, q_vars.q15, q_vars.q16)\n");
    preamble.push_str("#define _qe vec4(q_vars.q17, q_vars.q18, q_vars.q19, q_vars.q20)\n");
    preamble.push_str("#define _qf vec4(q_vars.q21, q_vars.q22, q_vars.q23, q_vars.q24)\n");
    preamble.push_str("#define _qg vec4(q_vars.q25, q_vars.q26, q_vars.q27, q_vars.q28)\n");
    preamble.push_str("#define _qh vec4(q_vars.q29, q_vars.q30, q_vars.q31, q_vars.q32)\n\n");

    // Layout bindings for main feedback texture and samplers
    preamble.push_str("layout(binding = 3) uniform texture2D feedback_texture;\n");
    preamble.push_str("layout(binding = 24) uniform sampler feedback_sampler;\n");
    preamble.push_str("#define sampler_fc_main sampler2D(feedback_texture, feedback_sampler)\n");
    preamble.push_str("#define sampler_main sampler2D(feedback_texture, feedback_sampler)\n");
    preamble.push_str("#define sampler_fw_main sampler_main\n\n");

    // MilkDrop per-warp/per-composite sampler aliases (sampler_pw_*, sampler_pc_*)
    // These are alternative names used by some presets for the same textures.
    preamble.push_str("#define sampler_pw_main sampler_main\n");
    preamble.push_str("#define sampler_pw_noise_lq sampler_noise_lq\n");
    preamble.push_str("#define sampler_pw_noise_mq sampler_noise_mq\n");
    preamble.push_str("#define sampler_pw_noise_hq sampler_noise_hq\n");
    preamble.push_str("#define sampler_pc_main sampler_main\n\n");

    // Layout bindings for noise textures/samplers
    preamble.push_str("layout(binding = 6) uniform texture2D noise_lq_texture;\n");
    preamble.push_str("layout(binding = 7) uniform sampler noise_lq_sampler;\n");
    preamble.push_str("#define sampler_noise_lq sampler2D(noise_lq_texture, noise_lq_sampler)\n");
    // project-m precedent: alias sampler_worms to sampler_noise_lq so presets
    // that declare `sampler sampler_worms;` (e.g. MilkDrop2077 R-series .0003/.0008/.0009)
    // resolve through the existing noise_lq binding.
    preamble.push_str("#define sampler_worms sampler_noise_lq\n");
    // fw/bw feedback aliases for noise textures (project-m: sampler_fw_* and
    // sampler_bw_* resolve to the same underlying texture/sampler pair).
    preamble.push_str("#define sampler_fw_noise_lq sampler_noise_lq\n");
    preamble.push_str("#define sampler_bw_noise_lq sampler_noise_lq\n\n");

    preamble.push_str("layout(binding = 8) uniform texture2D noise_mq_texture;\n");
    preamble.push_str("layout(binding = 9) uniform sampler noise_mq_sampler;\n");
    preamble.push_str("#define sampler_noise_mq sampler2D(noise_mq_texture, noise_mq_sampler)\n");
    preamble.push_str("#define sampler_fw_noise_mq sampler_noise_mq\n");
    preamble.push_str("#define sampler_bw_noise_mq sampler_noise_mq\n\n");

    preamble.push_str("layout(binding = 10) uniform texture2D noise_hq_texture;\n");
    preamble.push_str("layout(binding = 11) uniform sampler noise_hq_sampler;\n");
    preamble.push_str("#define sampler_noise_hq sampler2D(noise_hq_texture, noise_hq_sampler)\n");
    preamble.push_str("#define sampler_fw_noise_hq sampler_noise_hq\n");
    preamble.push_str("#define sampler_bw_noise_hq sampler_noise_hq\n\n");

    preamble.push_str("layout(binding = 12) uniform texture2D noisevol_hq_texture;\n");
    preamble.push_str("layout(binding = 13) uniform sampler noisevol_hq_sampler;\n");
    preamble.push_str(
        "#define sampler_noisevol_hq sampler2D(noisevol_hq_texture, noisevol_hq_sampler)\n",
    );
    preamble.push_str("#define sampler_fw_noisevol_hq sampler_noisevol_hq\n");
    preamble.push_str("#define sampler_bw_noisevol_hq sampler_noisevol_hq\n");
    // Alias noisevol_lq to noisevol_hq (same texture, same bindings 12-13)
    preamble.push_str("#define sampler_noisevol_lq sampler_noisevol_hq\n");
    preamble.push_str("#define sampler_fw_noisevol_lq sampler_noisevol_hq\n");
    preamble.push_str("#define sampler_bw_noisevol_lq sampler_noisevol_hq\n");
    // tex3D: noise volume lookup into a 2D atlas.
    // The volume is stored as 32 tiles of 32x32 in a single row (1024x32 atlas).
    // uv.z selects which slice; floor(uv.z * 32) gives the tile index.
    // uv.x and uv.y map within the selected tile.
    // noisevol_lq is aliased to the same atlas (first 16 slices usable).
    preamble.push_str("#define NOISEVOL_ATLAS_SLICE_COUNT 32.0\n");
    preamble.push_str("#define NOISEVOL_ATLAS_TILE_SIZE 32.0\n");
    preamble.push_str("#define NOISEVOL_ATLAS_WIDTH 1024.0\n");
    preamble.push_str("#define tex3D(s, uv) texture(s, vec2(((uv).x * NOISEVOL_ATLAS_TILE_SIZE + floor((uv).z * NOISEVOL_ATLAS_SLICE_COUNT) * NOISEVOL_ATLAS_TILE_SIZE) / NOISEVOL_ATLAS_WIDTH, (uv).y))\n\n");

    // D-05: Inject GLSL helper overloads (max/min with vec2+scalar, vec3+scalar)
    inject_glsl_helpers(&mut preamble);

    // Blur texture declarations at bindings 14-19
    preamble.push_str("layout(binding = 14) uniform texture2D blur1_texture;\n");
    preamble.push_str("layout(binding = 15) uniform sampler blur1_sampler;\n");
    preamble.push_str("layout(binding = 16) uniform texture2D blur2_texture;\n");
    preamble.push_str("layout(binding = 17) uniform sampler blur2_sampler;\n");
    preamble.push_str("layout(binding = 18) uniform texture2D blur3_texture;\n");
    preamble.push_str("layout(binding = 19) uniform sampler blur3_sampler;\n");
    preamble.push_str("#define sampler_blur1 sampler2D(blur1_texture, blur1_sampler)\n");
    preamble.push_str("#define sampler_blur2 sampler2D(blur2_texture, blur2_sampler)\n");
    preamble.push_str("#define sampler_blur3 sampler2D(blur3_texture, blur3_sampler)\n");
    preamble.push_str("#define texsize_blur1 vec4(1.0, 1.0, 1.0, 1.0)\n");
    preamble.push_str("#define texsize_blur2 vec4(1.0, 1.0, 1.0, 1.0)\n");
    preamble.push_str("#define texsize_blur3 vec4(1.0, 1.0, 1.0, 1.0)\n\n");

    // Random noise texture atlas at bindings 20-21 (reuses iChannel8 slot)
    preamble.push_str("layout(binding = 20) uniform texture2D rand_atlas_texture;\n");
    preamble.push_str("layout(binding = 21) uniform sampler rand_atlas_sampler;\n");
    // Each sampler_randNN samples from a 64x64 tile in the 256x256 atlas (4x4 grid)
    for n in 0..16 {
        let _tx = (n % 4) as f32 * 0.25;
        let _ty = (n / 4) as f32 * 0.25;
        preamble.push_str(&format!(
            "#define sampler_rand{:02} sampler2D(rand_atlas_texture, rand_atlas_sampler)\n",
            n
        ));
        preamble.push_str(&format!(
            "#define texsize_rand{:02} vec4(64.0, 64.0, 1.0, 1.0/64.0)\n",
            n
        ));
    }
    preamble.push('\n');

    preamble.push_str("layout(binding = 4) uniform texture2D audio_texture;\n");
    preamble.push_str("layout(binding = 5) uniform sampler audio_sampler;\n\n");

    // Texture pack samplers: all known MilkDrop texture names map to iChannel9
    // (bindings 22-23). At runtime, the actual texture is loaded from the
    // built-in texture pack and bound to this slot. If not found, a dummy texture is used.
    preamble.push_str("layout(binding = 22) uniform texture2D texpack_texture;\n");
    preamble.push_str("layout(binding = 23) uniform sampler texpack_sampler;\n");
    preamble.push_str("#define sampler_texpack sampler2D(texpack_texture, texpack_sampler)\n");
    // Map all known texture names to the texture pack sampler
    for name in TEXPACK_NAMES {
        preamble.push_str(&format!("#define sampler_{} sampler_texpack\n", name));
        preamble.push_str(&format!("#define sampler_fw_{} sampler_{}\n", name, name));
        preamble.push_str(&format!("#define sampler_bw_{} sampler_{}\n", name, name));
    }
    // Special compound texture names used by some presets
    preamble.push_str("#define sampler_rand00_smalltiled sampler_texpack\n");
    preamble.push_str("#define sampler_smalltiled sampler_texpack\n");
    preamble.push('\n');

    preamble
}

pub fn generate_milkdrop_functions(tex_wrap: bool) -> String {
    let mut funcs = String::new();

    // GetBlur helper functions — sample from pre-computed blur textures
    funcs.push_str("vec3 GetBlur1(vec2 uv) { return texture(sampler_blur1, uv).xyz; }\n");
    funcs.push_str("vec3 GetBlur2(vec2 uv) { return texture(sampler_blur2, uv).xyz; }\n");
    funcs.push_str("vec3 GetBlur3(vec2 uv) { return texture(sampler_blur3, uv).xyz; }\n\n");

    // Implicit sampler_main GetPixel overload
    funcs.push_str("vec3 GetPixel(vec2 uv) {\n");
    if tex_wrap {
        funcs.push_str("    return texture(sampler_main, fract(uv)).rgb;\n");
    } else {
        funcs.push_str("    return texture(sampler_main, clamp(uv, 0.0, 1.0)).rgb;\n");
    }
    funcs.push_str("}\n\n");

    // Saturate overloads
    funcs.push_str("float saturate(float x) { return clamp(x, 0.0, 1.0); }\n");
    funcs.push_str("vec2 saturate(vec2 x) { return clamp(x, vec2(0.0), vec2(1.0)); }\n");
    funcs.push_str("vec3 saturate(vec3 x) { return clamp(x, vec3(0.0), vec3(1.0)); }\n");
    funcs.push_str("vec4 saturate(vec4 x) { return clamp(x, vec4(0.0), vec4(1.0)); }\n\n");

    // Other utility stubs
    funcs.push_str("float get_fft(float pos) { return texture(sampler2D(audio_texture, audio_sampler), vec2(pos, 0.25)).r; }\n");
    funcs.push_str(
        "float get_fft_hz(float freq) { return get_fft(freq / (iSampleRate * 0.5)); }\n\n",
    );

    funcs.push_str("float lum(float c) { return c; }\n");
    funcs.push_str("float lum(vec2 c) { return dot(c, vec2(0.299, 0.587)); }\n");
    funcs.push_str("float lum(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }\n");
    funcs.push_str("float lum(vec4 c) { return dot(c.rgb, vec3(0.299, 0.587, 0.114)); }\n\n");

    // Lerp overloads
    funcs.push_str("float hlsl_lerp(float x, float y, float a) { return mix(x, y, a); }\n");
    funcs.push_str("vec2 hlsl_lerp(vec2 x, vec2 y, vec2 a) { return mix(x, y, a); }\n");
    funcs.push_str("vec2 hlsl_lerp(vec2 x, vec2 y, float a) { return mix(x, y, a); }\n");
    funcs.push_str("vec3 hlsl_lerp(vec3 x, vec3 y, vec3 a) { return mix(x, y, a); }\n");
    funcs.push_str("vec3 hlsl_lerp(vec3 x, vec3 y, float a) { return mix(x, y, a); }\n");
    funcs.push_str("vec4 hlsl_lerp(vec4 x, vec4 y, vec4 a) { return mix(x, y, a); }\n");
    funcs.push_str("vec4 hlsl_lerp(vec4 x, vec4 y, float a) { return mix(x, y, a); }\n");
    funcs.push_str("vec3 hlsl_lerp(vec3 x, float y, float a) { return mix(x, vec3(y), a); }\n");
    funcs.push_str("vec3 hlsl_lerp(float x, vec3 y, float a) { return mix(vec3(x), y, a); }\n");
    funcs.push_str("vec4 hlsl_lerp(vec4 x, float y, float a) { return mix(x, vec4(y), a); }\n");
    funcs.push_str("vec4 hlsl_lerp(float x, vec4 y, float a) { return mix(vec4(x), y, a); }\n");
    funcs.push_str("vec2 hlsl_lerp(vec2 x, float y, float a) { return mix(x, vec2(y), a); }\n");
    funcs.push_str("vec2 hlsl_lerp(float x, vec2 y, float a) { return mix(vec2(x), y, a); }\n");
    funcs
        .push_str("vec3 hlsl_lerp(vec3 x, int y, float a) { return mix(x, vec3(float(y)), a); }\n");
    funcs
        .push_str("vec4 hlsl_lerp(vec4 x, int y, float a) { return mix(x, vec4(float(y)), a); }\n");
    funcs
        .push_str("vec2 hlsl_lerp(vec2 x, int y, float a) { return mix(x, vec2(float(y)), a); }\n");
    funcs
        .push_str("vec3 hlsl_lerp(int x, vec3 y, float a) { return mix(vec3(float(x)), y, a); }\n");
    funcs
        .push_str("vec4 hlsl_lerp(int x, vec4 y, float a) { return mix(vec4(float(x)), y, a); }\n");
    funcs
        .push_str("vec2 hlsl_lerp(int x, vec2 y, float a) { return mix(vec2(float(x)), y, a); }\n");
    // Backlog item: shifter - liquid circuitry uses `lerp(GetBlur1(uv3).z +
    // GetBlur3(uv3).z, ret, ret)` which is `lerp(float, vec3, vec3)`. Naga
    // can't auto-promote the first arg, so we need this overload.
    funcs.push_str("vec3 hlsl_lerp(float x, vec3 y, vec3 a) { return mix(vec3(x), y, a); }\n\n");

    // Pow overloads
    funcs.push_str("float hlsl_pow(float x, float y) { return pow(x, y); }\n");
    funcs.push_str("vec2 hlsl_pow(vec2 x, vec2 y) { return pow(x, y); }\n");
    funcs.push_str("vec3 hlsl_pow(vec3 x, vec3 y) { return pow(x, y); }\n");
    funcs.push_str("vec4 hlsl_pow(vec4 x, vec4 y) { return pow(x, y); }\n");
    funcs.push_str("vec2 hlsl_pow(vec2 x, float y) { return pow(x, vec2(y)); }\n");
    funcs.push_str("vec3 hlsl_pow(vec3 x, float y) { return pow(x, vec3(y)); }\n");
    funcs.push_str("vec4 hlsl_pow(vec4 x, float y) { return pow(x, vec4(y)); }\n");
    // Integer exponent overloads (MilkDrop per-pixel frequently uses `pow(x, 3)`
    // where `3` is an int literal; GLSL's built-in pow requires matching types).
    funcs.push_str("float hlsl_pow(float x, int y) { return pow(x, float(y)); }\n");
    funcs.push_str("vec2 hlsl_pow(vec2 x, int y) { return pow(x, vec2(float(y))); }\n");
    funcs.push_str("vec3 hlsl_pow(vec3 x, int y) { return pow(x, vec3(float(y))); }\n");
    funcs.push_str("vec4 hlsl_pow(vec4 x, int y) { return pow(x, vec4(float(y))); }\n\n");

    // Custom MilkDrop math functions
    funcs.push_str("float sqr(float x) { return x * x; }\n");
    funcs.push_str("float equal(float a, float b) { return abs(a - b) < 1e-9 ? 1.0 : 0.0; }\n");
    funcs.push_str("float above(float a, float b) { return a > b ? 1.0 : 0.0; }\n");
    funcs.push_str("float below(float a, float b) { return a < b ? 1.0 : 0.0; }\n");
    funcs.push_str("float sigmoid(float x, float y) { return 1.0 / (1.0 + exp(-x * y)); }\n");
    funcs.push_str("float bnot(float x) { return x == 0.0 ? 1.0 : 0.0; }\n");
    funcs
        .push_str("float bor(float a, float b) { return float(int(round(a)) | int(round(b))); }\n");
    funcs.push_str(
        "float band(float a, float b) { return float(int(round(a)) & int(round(b))); }\n",
    );
    funcs.push_str(
        "float shr(float x, float n) { return float(int(round(x)) >> max(int(round(n)), 0)); }\n",
    );
    funcs.push_str(
        "float shl(float x, float n) { return float(int(round(x)) << max(int(round(n)), 0)); }\n",
    );
    funcs.push_str("float b2n(float x) { return x > 0.0 ? 1.0 : 0.0; }\n");
    funcs.push_str("float inv(float x) { return abs(x) < 1e-12 ? 0.0 : 1.0 / x; }\n");
    funcs.push_str("float hlsl_if(float cond, float true_val, float false_val) { return cond > 0.0 ? true_val : false_val; }\n");
    funcs.push_str("float hlsl_int(float x) { return trunc(x); }\n");
    funcs.push_str("float rand(float x) { return fract(sin(time * 12.9898) * 43758.5453) * x; }\n");
    funcs.push_str("float atan2(float y, float x) { return atan(y, x); }\n\n");

    funcs
}

pub const MILKDROP_WGSL_MAPPING: &str = r#"
// WGSL post-transpilation mapping rules (for reference during implementation):
// | GLSL (preamble)        | WGSL native                                      | Notes                        |
// | texture(sampler, uv)   | textureSample(tex, samp, uv)                     | Naga already handles this    |
// | sampler_main           | @group(0) @binding(3) var feedback_texture: texture_2d<f32>; var feedback_sampler: sampler; | Declared via layouts |
// | GetBlur1(uv)           | textureSample(mainTex, mainSamp, uv).rgb         | Function inlined by Naga     |
// | rot_s1_1               | uniform rot_s1_1: vec4;                          | Declared in uniform block    |
"#;

// ── D-05: GLSL helper overloads for mixed-type max/min ──
//
// These are MilkDrop-specific — Naga's GLSL frontend doesn't support
// max(vec2, float), max(int, float), etc. We provide named function
// overloads (not #define macros) to avoid shadowing built-in max/min
// that existing presets rely on for same-type calls.

static RE_INT_LITERAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[+-]?\d+$").expect("RE_INT_LITERAL: basic integer pattern"));

/// Check if the TOP-LEVEL expression is a vecN constructor call.
fn top_level_is_vec_constructor(expr: &str, prefix: &str) -> bool {
    let trimmed = expr.trim();
    if !trimmed.starts_with(prefix) || trimmed.len() <= prefix.len() {
        return false;
    }
    trimmed[prefix.len()..].trim_start().starts_with('(')
}

fn is_vec2_type(expr: &str) -> bool {
    top_level_is_vec_constructor(expr, "vec2")
}
fn is_vec3_type(expr: &str) -> bool {
    top_level_is_vec_constructor(expr, "vec3")
}
fn is_vec4_type(expr: &str) -> bool {
    top_level_is_vec_constructor(expr, "vec4")
}

fn is_int_type(expr: &str) -> bool {
    let trimmed = expr.trim();
    RE_INT_LITERAL.is_match(trimmed) || top_level_is_vec_constructor(trimmed, "int")
}

fn is_float_simple(expr: &str) -> bool {
    let trimmed = expr.trim();
    !is_vec2_type(trimmed)
        && !is_vec3_type(trimmed)
        && !is_vec4_type(trimmed)
        && !is_int_type(trimmed)
}

/// Given the contents of a max(...) or min(...) call, determine if it
/// needs rewriting and return the replacement suffix.
fn rewrite_mixed_max_min_call_args(args_str: &str, is_max: bool) -> Option<String> {
    let args_str = args_str.trim();
    let mut depth = 0i32;
    let mut comma_pos = None;
    for (i, ch) in args_str.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                comma_pos = Some(i);
                break;
            }
            _ => {}
        }
    }
    let comma_pos = comma_pos?;
    let first = args_str[..comma_pos].trim();
    let second = args_str[comma_pos + 1..].trim();
    let prefix = if is_max { "_tviz_max" } else { "_tviz_min" };

    if is_vec2_type(first) && is_float_simple(second) {
        return Some(format!("{0}_vec2_f({1}, {2})", prefix, first, second));
    }
    if is_float_simple(first) && is_vec2_type(second) {
        return Some(format!("{0}_f_vec2({1}, {2})", prefix, first, second));
    }
    if is_vec3_type(first) && is_float_simple(second) {
        return Some(format!("{0}_vec3_f({1}, {2})", prefix, first, second));
    }
    if is_float_simple(first) && is_vec3_type(second) {
        return Some(format!("{0}_f_vec3({1}, {2})", prefix, first, second));
    }
    if is_vec4_type(first) && is_float_simple(second) {
        return Some(format!("{0}_vec4_f({1}, {2})", prefix, first, second));
    }
    if is_float_simple(first) && is_vec4_type(second) {
        return Some(format!("{0}_f_vec4({1}, {2})", prefix, first, second));
    }
    if is_int_type(first) && is_float_simple(second) {
        return Some(format!("{0}_if({1}, {2})", prefix, first, second));
    }
    if is_float_simple(first) && is_int_type(second) {
        return Some(format!("{0}_fi({1}, {2})", prefix, first, second));
    }
    None
}

pub fn inject_glsl_helpers(preamble: &mut String) {
    preamble.push_str("// D-05: GLSL helper overloads for mixed-type max/min\n");
    preamble.push_str(
        "vec2 _tviz_max_vec2_f(vec2 a, float b) { return vec2(max(a.x, b), max(a.y, b)); }\n",
    );
    preamble.push_str(
        "vec2 _tviz_max_f_vec2(float a, vec2 b) { return vec2(max(a, b.x), max(a, b.y)); }\n",
    );
    preamble.push_str(
        "vec2 _tviz_min_vec2_f(vec2 a, float b) { return vec2(min(a.x, b), min(a.y, b)); }\n",
    );
    preamble.push_str(
        "vec2 _tviz_min_f_vec2(float a, vec2 b) { return vec2(min(a, b.x), min(a, b.y)); }\n",
    );
    preamble.push_str("vec3 _tviz_max_vec3_f(vec3 a, float b) { return vec3(max(a.x, b), max(a.y, b), max(a.z, b)); }\n");
    preamble.push_str("vec3 _tviz_max_f_vec3(float a, vec3 b) { return vec3(max(a, b.x), max(a, b.y), max(a, b.z)); }\n");
    preamble.push_str("vec3 _tviz_min_vec3_f(vec3 a, float b) { return vec3(min(a.x, b), min(a.y, b), min(a.z, b)); }\n");
    preamble.push_str("vec3 _tviz_min_f_vec3(float a, vec3 b) { return vec3(min(a, b.x), min(a, b.y), min(a, b.z)); }\n");
    preamble.push_str("vec4 _tviz_max_vec4_f(vec4 a, float b) { return vec4(max(a.x, b), max(a.y, b), max(a.z, b), max(a.w, b)); }\n");
    preamble.push_str("vec4 _tviz_max_f_vec4(float a, vec4 b) { return vec4(max(a, b.x), max(a, b.y), max(a, b.z), max(a, b.w)); }\n");
    preamble.push_str("vec4 _tviz_min_vec4_f(vec4 a, float b) { return vec4(min(a.x, b), min(a.y, b), min(a.z, b), min(a.w, b)); }\n");
    preamble.push_str("vec4 _tviz_min_f_vec4(float a, vec4 b) { return vec4(min(a, b.x), min(a, b.y), min(a, b.z), min(a, b.w)); }\n");
    preamble.push_str("float _tviz_max_if(int a, float b) { return max(float(a), b); }\n");
    preamble.push_str("float _tviz_max_fi(float a, int b) { return max(a, float(b)); }\n");
    preamble.push_str("float _tviz_min_if(int a, float b) { return min(float(a), b); }\n");
    preamble.push_str("float _tviz_min_fi(float a, int b) { return min(a, float(b)); }\n\n");
}

pub fn rewrite_reducible_overloads(glsl: &str) -> String {
    let mut result = String::new();
    let chars: Vec<char> = glsl.chars().collect();
    let mut idx = 0;

    while idx < chars.len() {
        let is_max = if idx + 3 < chars.len()
            && chars[idx..idx + 3].iter().collect::<String>() == "max"
            && (idx == 0 || !chars[idx - 1].is_alphanumeric() && chars[idx - 1] != '_')
        {
            Some(true)
        } else if idx + 3 < chars.len()
            && chars[idx..idx + 3].iter().collect::<String>() == "min"
            && (idx == 0 || !chars[idx - 1].is_alphanumeric() && chars[idx - 1] != '_')
        {
            Some(false)
        } else {
            None
        };

        if let Some(is_max) = is_max {
            let keyword_end = idx + 3;
            let mut scan = keyword_end;
            while scan < chars.len() && chars[scan].is_whitespace() {
                scan += 1;
            }
            if scan < chars.len() && chars[scan] == '(' {
                let start_args = scan + 1;
                let mut end_args = start_args;
                let mut paren_count = 1i32;
                while end_args < chars.len() {
                    match chars[end_args] {
                        '(' => paren_count += 1,
                        ')' => {
                            paren_count -= 1;
                            if paren_count == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    end_args += 1;
                }
                if paren_count == 0 {
                    let args_str: String = chars[start_args..end_args].iter().collect();
                    if let Some(replacement) = rewrite_mixed_max_min_call_args(&args_str, is_max) {
                        result.push_str(&replacement);
                        idx = end_args + 1;
                        continue;
                    }
                }
            }
        }
        result.push(chars[idx]);
        idx += 1;
    }
    result
}

pub fn generate_milkdrop_injection(glsl: &str, tex_wrap: bool, is_composite: bool) -> String {
    let stripped = RE_VERSION.replace_all(glsl, "").to_string();

    let tex_func = if tex_wrap {
        "#define tex2D(s, uv) texture(s, fract(uv)).xyz\n"
    } else {
        "#define tex2D(s, uv) (texture(s, clamp((uv), 0.0, 1.0)).xyz * (step(0.0, (uv).x) * step((uv).x, 1.0) * step(0.0, (uv).y) * step((uv).y, 1.0)))\n"
    };

    let preamble = format!(
        "{}\n{}\n{}\n{}",
        generate_milkdrop_preamble(),
        tex_func,
        generate_milkdrop_functions(tex_wrap),
        if is_composite {
            // Composite shader receives rad/ang as polar vertex attributes
            // matching projectM's composite mesh layout, plus hue_shader
            // per-vertex color.
            "layout(location = 2) in vec2 _rad_ang_in;\n\
             layout(location = 3) in vec4 _vDiffuse_in;\n\
             #define hue_shader _vDiffuse_in.xyz\n"
        } else {
            ""
        }
    );

    // For composite shaders, inject rad/ang as local variable declarations
    // after preamble injection (not as #define macros, which naga chokes on).
    let mut result = format!("{}\n\n{}", preamble, stripped);
    if is_composite {
        // Inject rad/ang local declarations right before the shader body
        let rad_ang_code = "\nfloat rad = _rad_ang_in.x;\nfloat ang = _rad_ang_in.y;\n";
        if let Some(pos) = result.find("void main()") {
            result.insert_str(pos, rad_ang_code);
        }
    }

    result
}

/// Fix MilkDrop-style variable shadowing where user code declares multi-name
/// declarations (e.g. `vec3 X, Y;`) and later re-declares individual names
/// (e.g. `float X = ...;` or `vec3 X = 0.0;`). GLSL does not allow
/// re-declaration of a variable in the same scope. MilkDrop's loose typing
/// permits this, so we strip the conflicting names from the earlier
/// multi-name declaration.
///
/// Also fixes:
/// - `int var = 1.0;` → `int var = 1;` (float literal for int type)
/// - `for(int i = 0.0; ...)` → `for(int i = 0; ...)` (float literal in for-loop init)
/// - `vec3 var = 0.0;` → `vec3 var = vec3(0.0);` (scalar init for vec type)
fn fix_variable_shadowing(glsl: &str) -> String {
    let lines: Vec<&str> = glsl.lines().collect();

    // First pass: find all single-name declarations with initializers.
    // These represent "re-declarations" that override earlier multi-name decls.
    let mut declared_names = std::collections::HashSet::new();
    let type_prefixes = [
        "float ", "int ", "bool ", "vec2 ", "vec3 ", "vec4 ", "mat2 ", "mat3 ", "mat4 ",
    ];
    for line in &lines {
        let trimmed = line.trim();
        for prefix in &type_prefixes {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let name_part = if let Some(eq_pos) = rest.find('=') {
                    &rest[..eq_pos]
                } else {
                    rest
                };
                let name = name_part.trim();
                if !name.is_empty()
                    && !name.contains(',')
                    && !name.contains('(')
                    && !name.contains('[')
                {
                    declared_names.insert(name.to_string());
                }
            }
        }
    }

    let mut result = String::with_capacity(glsl.len());
    for line in &lines {
        let trimmed = line.trim();

        // Fix `for(int i = float_literal; ...)` — convert float to int in for-loop init
        if trimmed.starts_with("for(int ") || trimmed.starts_with("for (int ") {
            let fixed = fix_for_loop_int_init(trimmed);
            let indent = &line[..line.len() - line.trim_start().len()];
            result.push_str(&format!("{}{}\n", indent, fixed));
            continue;
        }

        // Fix `int var = float_literal;` — convert float literal to int literal
        if let Some(rest) = trimmed.strip_prefix("int ")
            && let Some(eq_pos) = rest.find('=')
        {
            let name = rest[..eq_pos].trim();
            let val_raw = &rest[eq_pos + 1..];
            let val = if let Some(comment_pos) = val_raw.find("//") {
                val_raw[..comment_pos].trim_end_matches(';').trim()
            } else {
                val_raw.trim_end_matches(';').trim()
            };
            if !name.contains(',')
                && !name.contains('(')
                && !name.contains('[')
                && let Ok(f) = val.parse::<f64>()
            {
                let indent = &line[..line.len() - line.trim_start().len()];
                let int_val = f as i64;
                result.push_str(&format!("{}int {} = {};\n", indent, name, int_val));
                continue;
            }
        }

        // Rewrite multi-name vec2/vec3/vec4 declarations
        let mut rewritten = false;
        for prefix in &["vec2 ", "vec3 ", "vec4 "] {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let names_part = rest.trim_end_matches(';').trim();
                // Only treat as multi-name declaration if there's a top-level comma
                let has_top_level_comma = {
                    let mut depth = 0i32;
                    names_part.chars().any(|c| {
                        match c {
                            '(' => depth += 1,
                            ')' => depth -= 1,
                            ',' if depth == 0 => return true,
                            _ => {}
                        }
                        false
                    })
                };
                if has_top_level_comma {
                    // Split only on top-level commas (not inside parentheses)
                    let mut names = Vec::new();
                    let mut depth = 0i32;
                    let mut start = 0;
                    for (i, c) in names_part.char_indices() {
                        match c {
                            '(' => depth += 1,
                            ')' => depth -= 1,
                            ',' if depth == 0 => {
                                let name = names_part[start..i].trim();
                                if !name.is_empty() {
                                    names.push(name);
                                }
                                start = i + 1;
                            }
                            _ => {}
                        }
                    }
                    let last = names_part[start..].trim();
                    if !last.is_empty() {
                        names.push(last);
                    }
                    let kept: Vec<&str> = names
                        .iter()
                        .filter(|n| !declared_names.contains(*n as &str))
                        .copied()
                        .collect();
                    if kept.len() < names.len() {
                        if kept.is_empty() {
                            rewritten = true;
                            break;
                        } else {
                            let indent = &line[..line.len() - line.trim_start().len()];
                            let ty = prefix.trim_end();
                            result.push_str(&format!("{} {} {};\n", indent, ty, kept.join(", ")));
                            rewritten = true;
                            break;
                        }
                    }
                }
            }
        }
        if !rewritten {
            result.push_str(line);
            result.push('\n');
        }
    }
    result
}

/// Fix `for(int i = 0.0; i<depth; i++)` → `for(int i = 0; i<depth; i++)`
fn fix_for_loop_int_init(trimmed: &str) -> String {
    let mut result = String::with_capacity(trimmed.len());
    let mut remaining = trimmed;
    while !remaining.is_empty() {
        if remaining.starts_with("int ") {
            let after_int = &remaining[4..];
            if let Some(name_end) = after_int.find(|c: char| !c.is_alphanumeric() && c != '_') {
                let name = &after_int[..name_end];
                let rest = after_int[name_end..].trim_start();
                if let Some(eq_rest) = rest.strip_prefix('=') {
                    let eq_rest = eq_rest.trim_start();
                    let lit_end = eq_rest.find([';', '<', '>', ',']).unwrap_or(eq_rest.len());
                    let lit = eq_rest[..lit_end].trim();
                    if let Ok(f) = lit.parse::<f64>() {
                        let int_lit = f as i64;
                        let prefix_len = trimmed.len() - remaining.len();
                        let consumed = prefix_len
                            + 4
                            + name.len()
                            + 1
                            + (rest.len() - eq_rest.len())
                            + lit_end;
                        result.push_str(&format!("int {} = {}", name, int_lit));
                        remaining = &trimmed[consumed..];
                        continue;
                    }
                }
            }
        }
        result.push(remaining.chars().next().unwrap());
        remaining = &remaining[remaining.chars().next().unwrap().len_utf8()..];
    }
    result
}

/// Build a map from variable name to its declared type ("float", "vec2", "vec3", "vec4").
/// Includes known MilkDrop built-in scalars.
fn build_var_types(glsl: &str) -> HashMap<String, String> {
    let mut vars: HashMap<String, String> = [
        "time",
        "bass",
        "mid",
        "treble",
        "total_energy",
        "spectral_flux",
        "delta_time",
        "rad",
        "ang",
        "bass_att",
        "mid_att",
        "treble_att",
        "total_energy_att",
        "use_it",
    ]
    .into_iter()
    .map(|n| (n.to_string(), "float".to_string()))
    .collect();

    let type_prefixes = ["float ", "vec2 ", "vec3 ", "vec4 "];
    for line in glsl.lines() {
        let trimmed = line.trim();
        for prefix in &type_prefixes {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let name_part = if let Some(eq_pos) = rest.find('=') {
                    &rest[..eq_pos]
                } else if let Some(semi_pos) = rest.find(';') {
                    &rest[..semi_pos]
                } else {
                    rest
                };
                let ty = prefix.trim_end();
                // Handle comma-separated declarations like `float crisp, blur;`
                for name in name_part.split(',') {
                    let name = name.trim();
                    if !name.is_empty() && !name.contains('(') && !name.contains('[') {
                        vars.insert(name.to_string(), ty.to_string());
                    }
                }
            }
        }
    }
    vars
}

/// Rewrite scalar swizzle broadcasts like `float_var.xxx` → `vec3(float_var)`,
/// `float_var.xx` → `vec2(float_var)`, `float_var.x` → `float_var`.
/// MilkDrop HLSL allows `.xxx` on scalars as a broadcast; GLSL has no field lookup on scalars.
fn fix_scalar_swizzle_broadcast(glsl: &str) -> String {
    let var_types = build_var_types(glsl);
    let re = Regex::new(r"\b([a-zA-Z_]\w*)\.([xyzrgbawXYZRGBAW]{1,4})\b").unwrap();

    re.replace_all(glsl, |caps: &regex::Captures| {
        let ident = &caps[1];
        let swizzle = &caps[2];
        if var_types.get(ident).is_some_and(|t| t == "float") {
            match swizzle.len() {
                1 => ident.to_string(),
                2 => format!("vec2({})", ident),
                3 => format!("vec3({})", ident),
                4 => format!("vec4({})", ident),
                _ => caps[0].to_string(),
            }
        } else {
            caps[0].to_string()
        }
    })
    .to_string()
}

fn is_scalar_value(expr: &str, var_types: &HashMap<String, String>) -> bool {
    let e = expr.trim();
    if e.parse::<f64>().is_ok() {
        return true;
    }
    if let Some(ty) = var_types.get(e) {
        return ty == "float";
    }
    let scalar_funcs = [
        "lum", "dot", "length", "sqr", "above", "below", "bnot", "inv", "b2n",
    ];
    for fname in &scalar_funcs {
        if let Some(rest) = e.strip_prefix(fname) {
            // Allow whitespace between function name and `(` e.g. `lum (tex2D(...))`
            if rest.trim_start().starts_with('(') {
                return true;
            }
        }
    }
    false
}

fn vec_dim<'a>(name: &str, var_types: &'a HashMap<String, String>) -> Option<&'a str> {
    var_types
        .get(name)
        .map(|s| s.as_str())
        .filter(|t| *t != "float")
}

/// Wrap scalar RHS in `vecN(...)` for `vec var = scalar_expr;` initialisations
/// and compound assignments like `vec *= scalar`.
fn fix_scalar_assignment_broadcast(glsl: &str) -> String {
    let var_types = build_var_types(glsl);
    let mut result = String::with_capacity(glsl.len());

    let assign_re = Regex::new(r"^([a-zA-Z_]\w*)\s*(\*=|/=|\+=|-=|=)\s*(.+);$").unwrap();

    for line in glsl.lines() {
        let trimmed = line.trim();
        let indent = &line[..line.len() - line.trim_start().len()];
        let mut handled = false;

        // Case 1: vec_type var = expr;
        for prefix in &["vec2 ", "vec3 ", "vec4 "] {
            if let Some(rest) = trimmed.strip_prefix(prefix)
                && let Some(eq_pos) = rest.find('=')
            {
                let name = rest[..eq_pos].trim();
                let val = rest[eq_pos + 1..].trim_end_matches(';').trim();
                if !name.contains(',') && !name.contains('(') && is_scalar_value(val, &var_types) {
                    let dim = prefix.trim();
                    result.push_str(&format!("{}{} {} = {}({});\n", indent, dim, name, dim, val));
                    handled = true;
                    break;
                }
            }
        }
        if handled {
            continue;
        }

        // Case 2: var = expr; or var op= expr;
        if let Some(caps) = assign_re.captures(trimmed) {
            let var_name = caps.get(1).unwrap().as_str();
            let op = caps.get(2).unwrap().as_str();
            let expr = caps.get(3).unwrap().as_str().trim();

            if let Some(dim) = vec_dim(var_name, &var_types)
                && is_scalar_value(expr, &var_types)
            {
                result.push_str(&format!(
                    "{}{} {} {}({});\n",
                    indent, var_name, op, dim, expr
                ));
                handled = true;
            }
        }

        if !handled {
            result.push_str(line);
            result.push('\n');
        }
    }

    result
}

/// Fix mixed-type comparisons and arithmetic where a vec variable is compared
/// with a scalar literal (e.g. `noise >= 0.4` → `noise >= vec3(0.4)`).
/// Also handles compound assignments (e.g. `c *= 2.0` → `c *= vec3(2.0)`)
/// as a belt-and-suspenders measure (Step 2 may have already caught these).
fn fix_mixed_type_comparisons(glsl: &str) -> String {
    let var_types = build_var_types(glsl);
    let vec_names: Vec<(String, String)> = var_types
        .iter()
        .filter(|(_, ty)| ty.as_str() != "float")
        .map(|(n, ty)| (n.clone(), ty.clone()))
        .collect();

    if vec_names.is_empty() {
        return glsl.to_string();
    }

    let mut result = String::with_capacity(glsl.len());

    for line in glsl.lines() {
        let mut processed = line.to_string();

        for (var_name, dim) in &vec_names {
            let escaped = regex::escape(var_name);

            // Pattern 1: var <comp_op> literal
            let re_comp = Regex::new(&format!(
                r"(\b{}\s*(?:>=|<=|>|<|==|!=)\s*)(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)",
                escaped
            ))
            .unwrap();
            processed = re_comp
                .replace_all(&processed, |caps: &regex::Captures| {
                    format!("{}{}({})", &caps[1], dim, &caps[2])
                })
                .to_string();

            // Pattern 2: literal <comp_op> var
            let re_comp2 = Regex::new(&format!(
                r"(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)\s*(?:>=|<=|>|<|==|!=)\s*({}\b)",
                escaped
            ))
            .unwrap();
            processed = re_comp2
                .replace_all(&processed, |caps: &regex::Captures| {
                    format!("{}({}) {} {}", dim, &caps[1], &caps[2], var_name)
                })
                .to_string();

            // Pattern 3: var <compound_arith> literal (e.g. `c *= 2.0`)
            let re_compound = Regex::new(&format!(
                r"(\b{}\s*(?:\*=|/=|\+=|-=))\s*(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)",
                escaped
            ))
            .unwrap();
            processed = re_compound
                .replace_all(&processed, |caps: &regex::Captures| {
                    format!("{} {}({})", &caps[1], dim, &caps[2])
                })
                .to_string();
        }

        result.push_str(&processed);
        result.push('\n');
    }

    result
}

/// Expand multi-component swizzle writes like `ret.yz = expr;` into individual
/// component assignments (`ret.y = expr;\nret.z = expr;`). MilkDrop HLSL allows
/// multi-component writes; Naga's GLSL frontend rejects them.
fn fix_multicomponent_swizzle_write(glsl: &str) -> String {
    let re = Regex::new(r"\b([a-zA-Z_]\w*)\.([xyzrgbawXYZRGBAW]{2,4})\s*=").unwrap();
    let mut result = String::with_capacity(glsl.len());

    for line in glsl.lines() {
        if let Some(caps) = re.captures(line) {
            let var_name = caps.get(1).unwrap().as_str();
            let swizzle = caps.get(2).unwrap().as_str();
            let after_assign = &line[caps.get(0).unwrap().end()..];

            if let Some(semi_pos) = after_assign.find(';') {
                let expr = after_assign[..semi_pos].trim();

                let mut expanded = String::new();
                let indent = &line[..line.len() - line.trim_start().len()];
                for ch in swizzle.chars() {
                    expanded.push_str(&format!("{}{}.{} = {};\n", indent, var_name, ch, expr));
                }
                result.push_str(&expanded);
            } else {
                result.push_str(line);
                result.push('\n');
            }
        } else {
            result.push_str(line);
            result.push('\n');
        }
    }

    result
}

/// Check if `expr` is entirely wrapped in a scalar-returning function call
/// at the outermost level (e.g. `lum(GetBlur1(...))` → true,
/// `saturate(b)*vec3(1.0)` → false, `lum (tex2D(...))` → true).
fn expr_wrapped_in_scalar_fn(expr: &str) -> bool {
    let trimmed = expr.trim();
    let scalar_outer = [
        "lum",
        "length",
        "saturate",
        "abs",
        "fract",
        "floor",
        "ceil",
        "trunc",
        "round",
        "sqrt",
        "dot",
        "distance",
        "sign",
        "int",
        "get_fft",
        "get_fft_hz",
        "above",
        "below",
        "bnot",
        "equal",
    ];
    for fname in &scalar_outer {
        if let Some(rest) = trimmed.strip_prefix(fname) {
            let after_name = rest.trim_start();
            if let Some(paren_rest) = after_name.strip_prefix('(') {
                // Find the matching closing paren for this function call
                let mut depth: i32 = 1;
                for (i, ch) in paren_rest.char_indices() {
                    match ch {
                        '(' => depth += 1,
                        ')' => {
                            depth -= 1;
                            if depth == 0 {
                                // Everything after the closing paren must be whitespace
                                return paren_rest[i + 1..].trim().is_empty();
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    false
}

/// Detect if an expression likely evaluates to a vector type (vec2/3/4).
/// Uses a conservative heuristic — only returns `true` for expressions
/// containing irrefutably vec-returning function calls or vec4 macros.
/// AVOIDS checking swizzles (may appear inside `length()`, `lum()`, etc.)
/// and vec constructors (may be inside `length()`, `saturate()`, etc.).
fn is_likely_vector_ge(expr: &str, min_components: usize) -> bool {
    let trimmed = expr.trim();

    // If the expression is entirely wrapped in a known scalar-returning function
    // at the outermost level, it's not vector (e.g. `lum(GetBlur1(...))`).
    // Handles `lum (tex2D(...))` with spaces between name and `(`.
    if expr_wrapped_in_scalar_fn(trimmed) {
        return false;
    }

    // If the expression ends with a single-component swizzle (`.x`, `.r`, etc.)
    // AND there's no arithmetic operator before the swizzle, it's already scalar.
    if let Some(dot_pos) = trimmed.rfind('.') {
        let after_dot = trimmed[dot_pos + 1..].trim_end();
        if after_dot.len() == 1 && "xyzrgbawXYZRGBAW".contains(after_dot) {
            let before_dot = trimmed[..dot_pos].trim_end();
            // If the part before `.x` contains no arithmetic, the swizzle
            // applies to the whole expression (e.g. `GetPixel(uv).x`).
            if !before_dot.contains('+')
                && !before_dot.contains('-')
                && !before_dot.contains('*')
                && !before_dot.contains('/')
            {
                return false;
            }
        }
    }

    // Known vec-returning function calls (always return vec3+)
    let vec_funcs = [
        "GetPixel(",
        "GetBlur1(",
        "GetBlur2(",
        "GetBlur3(",
        "tex2D(",
        "normalize(",
        "cross(",
    ];
    // texture(...) returns vec4
    let vec4_funcs = ["texture(", "textureLod("];
    // roam macros expand to vec4
    let vec4_macros = ["roam_cos", "roam_sin", "slow_roam_cos", "slow_roam_sin"];

    for f in &vec_funcs {
        if expr.contains(f) {
            return true;
        }
    }
    if min_components >= 3 {
        for f in &vec4_funcs {
            if expr.contains(f) {
                return true;
            }
        }
    }
    if min_components >= 4 {
        for m in &vec4_macros {
            if expr.contains(m) {
                return true;
            }
        }
    }

    false
}

/// Fix implicit vector truncation in assignments. HLSL allows assigning a
/// wider vector to a narrower one (e.g. `float x = vec3_expr;` → keeps `.x`).
/// GLSL requires explicit swizzle truncation.
fn fix_vector_truncation(glsl: &str) -> String {
    let var_types = build_var_types(glsl);
    let decl_re = Regex::new(r"^(float|vec2|vec3|vec4)\s+([a-zA-Z_]\w*)\s*=\s*(.+);$").unwrap();
    let assign_re = Regex::new(r"^([a-zA-Z_]\w*)\s*=\s*(.+);$").unwrap();

    let mut result = String::with_capacity(glsl.len());

    for line in glsl.lines() {
        let trimmed = line.trim();
        let indent = &line[..line.len() - line.trim_start().len()];
        let mut handled = false;

        // Case 1: declared variable: `float x = expr;` or `vec2 x = expr;`
        if let Some(caps) = decl_re.captures(trimmed) {
            let ty = caps.get(1).unwrap().as_str();
            let name = caps.get(2).unwrap().as_str();
            let expr = caps.get(3).unwrap().as_str();
            let twiddle = match ty {
                "float" if is_likely_vector_ge(expr, 2) => Some("x"),
                "vec2" if is_likely_vector_ge(expr, 3) => Some("xy"),
                "vec3" if is_likely_vector_ge(expr, 4) => Some("xyz"),
                _ => None,
            };
            if let Some(swiz) = twiddle {
                result.push_str(&format!(
                    "{}{} {} = ({}).{};\n",
                    indent, ty, name, expr, swiz
                ));
                handled = true;
            }
        }

        // Case 2: re-assignment: `x = expr;` where x's declared type is narrower
        if !handled && let Some(caps) = assign_re.captures(trimmed) {
            let name = caps.get(1).unwrap().as_str();
            let expr = caps.get(2).unwrap().as_str();
            if let Some(decl_ty) = var_types.get(name) {
                let twiddle = match decl_ty.as_str() {
                    "float" if is_likely_vector_ge(expr, 2) => Some("x"),
                    "vec2" if is_likely_vector_ge(expr, 3) => Some("xy"),
                    "vec3" if is_likely_vector_ge(expr, 4) => Some("xyz"),
                    _ => None,
                };
                if let Some(swiz) = twiddle {
                    result.push_str(&format!("{}{} = ({}).{};\n", indent, name, expr, swiz));
                    handled = true;
                }
            }
        }

        if !handled {
            result.push_str(line);
            result.push('\n');
        }
    }

    result
}

/// Transpile a MilkDrop shader (warp or composite) to WGSL using the
/// preamble-first approach.
/// `is_composite` controls whether rad/ang vertex attribute declarations
/// are injected into the preamble (composite mesh grid only).
pub fn transpile_milkdrop(
    source: &str,
    tex_wrap: bool,
    is_composite: bool,
) -> Result<String, String> {
    // 1. Preprocess tex2D calls (1, 2, or 3 arguments) into appropriate texture lookups returning vec3 (.xyz)
    // while applying clamping or wrapping based on the tex_wrap configuration.
    // We use balanced parentheses matching to support nested parenthesis in the arguments (e.g. `floor(my_uv)`).
    let preprocessed = if tex_wrap {
        let s = RE_TEX2D_3
            .replace_all(source, "texture($1, fract(($2) + ($3))).xyz")
            .to_string();
        let s = RE_TEX2D_2
            .replace_all(&s, "texture($1, fract($2)).xyz")
            .to_string();
        RE_TEX2D_1
            .replace_all(&s, "texture(sampler_main, fract($1)).xyz")
            .to_string()
    } else {
        let s = RE_TEX2D_3.replace_all(
            source,
            "(texture($1, clamp(($2) + ($3), 0.0, 1.0)).xyz * (step(0.0, (($2) + ($3)).x) * step((($2) + ($3)).x, 1.0) * step(0.0, (($2) + ($3)).y) * step((($2) + ($3)).y, 1.0)))"
        ).to_string();
        let s = RE_TEX2D_2.replace_all(
            &s,
            "(texture($1, clamp(($2), 0.0, 1.0)).xyz * (step(0.0, ($2).x) * step(($2).x, 1.0) * step(0.0, ($2).y) * step(($2).y, 1.0)))"
        ).to_string();
        RE_TEX2D_1.replace_all(
            &s,
            "(texture(sampler_main, clamp(($1), 0.0, 1.0)).xyz * (step(0.0, ($1).x) * step(($1).x, 1.0) * step(0.0, ($1).y) * step(($1).y, 1.0)))"
        ).to_string()
    };

    // 4. Preprocess for Naga (run only on user source to protect the preamble)
    let preprocessed = preprocess_for_naga(&preprocessed);
    // 4a. D-05: Rewrite mixed-type max/min calls (vec2+scalar, int+float) that
    // Naga's GLSL frontend can't handle. Applied after general preprocessing
    // but before q-var rewrite so both user code patterns are covered.
    let preprocessed = rewrite_reducible_overloads(&preprocessed);

    // 4b. D-03 q-var refactor: rewrite q1..q32 references in the user shader
    // to q_vars.q1..q_vars.q32 so they route through the named uniform block
    // declared in the GLSL preamble (no stack-local copies). Applied BEFORE
    // preamble injection so the rewriter only sees user code — the preamble's
    // `q1`..`q32` field names and the `_qa`..`_qh` macro definitions are not
    // touched (they are already in the form needed by GLSL, and Naga).
    let preprocessed = super::milkdrop_rewriter::rewrite_q_vars_in_warp(&preprocessed);

    // 4c. Fix MilkDrop-style variable shadowing where user code declares
    // `vec3 X, Y;` then later re-declares `float X = ...;`. GLSL forbids
    // re-declaration in the same scope; MilkDrop's loose typing allows it.
    let preprocessed = fix_variable_shadowing(&preprocessed);

    // 4d. Rewrite scalar swizzle broadcasts (e.g. `float_var.xxx` → `vec3(float_var)`)
    let preprocessed = fix_scalar_swizzle_broadcast(&preprocessed);

    // 4e. Broadcast scalar RHS in vec assignments (e.g. `vec3 var = 0.0` → `vec3 var = vec3(0.0)`)
    let preprocessed = fix_scalar_assignment_broadcast(&preprocessed);

    // 4f. Fix mixed-type comparisons (vec3 >= float → vec3 >= vec3(float))
    let preprocessed = fix_mixed_type_comparisons(&preprocessed);

    // 4g. Expand multi-component swizzle writes to individual assignments
    let preprocessed = fix_multicomponent_swizzle_write(&preprocessed);

    // 4h. Truncate wider vector expressions assigned to narrower targets
    // (HLSL implicit `.x`/`.xy`/`.xyz` truncation)
    let preprocessed = fix_vector_truncation(&preprocessed);

    // 5. Inject MilkDrop preamble
    let injected = generate_milkdrop_injection(&preprocessed, tex_wrap, is_composite);

    // 5b. Strip local `sampler sampler_worms;` declarations — the GLSL preamble
    // aliases sampler_worms to sampler_noise_lq, so naga only sees references
    // (which now resolve via the alias) and never the unknown declaration.
    let injected = super::milkdrop_rewriter::strip_sampler_worms_declarations(&injected);

    // 6. Transpile via Naga
    let wgsl = match glsl_to_wgsl(&injected) {
        Ok(w) => {
            super::milkdrop_rewriter::ACTIVE_SOURCE_MAPPINGS.with(|cell| {
                *cell.borrow_mut() = None;
            });
            w
        }
        Err(e) => {
            tracing::trace!("--- PREPROCESSED GLSL (MilkDrop) ---");
            for (i, line) in injected.lines().enumerate() {
                tracing::trace!("{:4}: {}", i + 1, line);
            }
            tracing::trace!("-------------------------------------");

            let mut formatted_err = e.clone();
            if let Some((start, _)) = crate::shaders::error_log::extract_naga_span(&e) {
                let mut pos = 0;
                for line in preprocessed.lines() {
                    let trimmed = line.trim();
                    if !trimmed.is_empty()
                        && trimmed.len() > 3
                        && let Some(p) = injected.find(trimmed)
                        && let Some(prep_pos) = preprocessed.find(trimmed)
                        && p >= prep_pos
                    {
                        pos = p - prep_pos;
                        break;
                    }
                }
                if (start as usize) >= pos {
                    let relative_start = (start as usize) - pos;
                    if let Some((line, col)) =
                        super::milkdrop_rewriter::lookup_original_position(relative_start)
                    {
                        formatted_err = format!("line {}, col {}: {}", line, col, e);
                    }
                }
            }

            super::milkdrop_rewriter::ACTIVE_SOURCE_MAPPINGS.with(|cell| {
                *cell.borrow_mut() = None;
            });
            return Err(formatted_err);
        }
    };

    // 7. Post-process WGSL
    let wgsl = postprocess_wgsl(&wgsl);

    Ok(wgsl)
}

/// D-02: Transpile a MilkDrop preset's per_pixel_* equations into a complete
/// WGSL fragment shader. The resulting shader runs once per pixel, with the
/// per_pixel_main() function body computed by joining the user's
/// per_pixel_1, per_pixel_2, ... lines (skipping blank lines and GLSL-style
/// comments starting with `//`).
///
/// The per_pixel fragment shader is a *write-only* side-effect pass: it
/// reads the per_pixel system variables (dx, dy, cx, cy, sx, sy, warp, zoom,
/// rot) from the `q_vars` storage buffer, runs the user's math against
/// per-pixel locals (thresh, dx_r, dy_r, rx, ry, bass_thresh, rot_residual,
/// du, dv, dist, ang2, mult, zm, foo, x, y, rad, ang), then writes the
/// per_pixel system variables back to `q_vars`. The output color is
/// discarded (composite of `(0,0,0,0)`); the GPU warp pass downstream reads
/// the updated q_vars.
///
/// This is the true fragment-shader implementation of project-m's per_pixel
/// pass — the previous architecture baked per_vertex_*-style math into a
/// 32x24 CPU grid, which didn't actually run per-pixel math (per_vertex_*
/// declarations shadowed it in the AST). See D-02 plan for full rationale.
pub fn transpile_per_pixel(per_pixel_eqs: &[String]) -> Result<String, String> {
    let mut body_lines = Vec::with_capacity(per_pixel_eqs.len());
    let mut all_idents = std::collections::HashSet::new();

    for (line_idx, line) in per_pixel_eqs.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }

        let clean_line = if let Some(comment_pos) = trimmed.find("//") {
            &trimmed[..comment_pos]
        } else {
            trimmed
        };

        let eq_rewritten =
            crate::shaders::milkdrop_rewriter::rewrite_buffer_expressions(clean_line);
        // Tolerate the common malformed leading-dot shorthand `.-53` -> `-.53`
        // (a `.` immediately before a negative literal) seen in some presets.
        let eq_rewritten = eq_rewritten.replace(".-", "-.");

        let tokens = match crate::shaders::math_expr::tokenize(&eq_rewritten) {
            Ok(toks) => toks,
            Err(e) => {
                return Err(format!(
                    "line: {}, col: 1: Tokenization error: {}",
                    line_idx + 1,
                    e
                ));
            }
        };

        if tokens.is_empty() {
            continue;
        }

        let mut parser = crate::shaders::math_expr::Parser::new(tokens);
        let parsed = match parser.parse_expr_line() {
            Ok(expr) => expr,
            Err(e) => {
                return Err(format!(
                    "line: {}, col: 1: Parse error: {}",
                    line_idx + 1,
                    e
                ));
            }
        };

        crate::shaders::math_expr::collect_idents(&parsed, &mut all_idents);

        let transformed = crate::shaders::math_expr::transform(parsed);

        let glsl_str = transformed.to_glsl();
        if !glsl_str.trim().is_empty() {
            body_lines.push(format!("    {};", glsl_str.trim_end_matches(';')));
        }
    }

    let body = body_lines.join("\n");
    if body.is_empty() {
        return Err("per_pixel_eqs is empty (no per_pixel_* lines found)".to_string());
    }

    let mut excluded = std::collections::HashSet::new();
    for name in &[
        "void",
        "float",
        "int",
        "bool",
        "vec2",
        "vec3",
        "vec4",
        "main",
        "discard",
        "return",
        "struct",
        "true",
        "false",
        "const",
        "uniform",
        "buffer",
        "in",
        "out",
        "sin",
        "cos",
        "tan",
        "asin",
        "acos",
        "atan",
        "atan2",
        "sqr",
        "sqrt",
        "pow",
        "exp",
        "log",
        "log10",
        "abs",
        "sign",
        "min",
        "max",
        "trunc",
        "fract",
        "round",
        "clamp",
        "mix",
        "above",
        "below",
        "sigmoid",
        "bnot",
        "bor",
        "band",
        "shr",
        "shl",
        "b2n",
        "inv",
        "hlsl_if",
        "hlsl_int",
        "hlsl_pow",
        "hlsl_lerp",
        "rand",
        "GetBlur1",
        "GetBlur2",
        "GetBlur3",
        "GetPixel",
        "texture",
        "sampler2D",
        "dot",
        "length",
        "normalize",
        "dx",
        "dy",
        "cx",
        "cy",
        "sx",
        "sy",
        "warp",
        "zoom",
        "rot",
        "thresh",
        "dx_r",
        "dy_r",
        "rx",
        "ry",
        "bass_thresh",
        "rot_residual",
        "du",
        "dv",
        "dist",
        "ang2",
        "mult",
        "zm",
        "foo",
        "x",
        "y",
        "rad",
        "ang",
        "uv_in",
        "fragColor",
        "time",
        "bass",
        "mid",
        "treble",
        "treb",
        "vol",
        "bass_att",
        "mid_att",
        "treble_att",
        "treb_att",
        "total_energy",
        "total_energy_att",
        "vol_att",
        "spectral_flux",
        "beat",
        "delta_time",
        "resolution",
        "q_vars",
        "fps",
        "frame",
        "progress",
        "aspect",
        "texsize",
    ] {
        excluded.insert(name.to_string());
    }

    for idx in 1..=32 {
        excluded.insert(format!("q{}", idx));
        excluded.insert(format!("Q{}", idx));
    }

    let mut declarations = String::new();
    let mut sorted_locals: Vec<String> = all_idents
        .into_iter()
        .filter(|name| !excluded.contains(name))
        .collect();
    sorted_locals.sort();

    for var in sorted_locals {
        declarations.push_str(&format!("    float {} = 0.0;\n", var));
    }

    // 2. Build the GLSL source for the per_pixel fragment shader.
    //
    //    Layout (after preamble injection by transpile_milkdrop):
    //      - AudioBlock uniforms (binding 0) — bass, mid, treble, time, ...
    //      - q_vars storage buffer (binding 25) — q1..q32 + dx/dy/cx/cy/sx/sy/warp/zoom/rot
    //      - main() — read q_vars, declare locals, compute x/y/rad/ang,
    //                 run user equations inline, write back to q_vars, return
    //                 vec4(0,0,0,0)
    //
    //    We inline the user equations directly inside main so that all the local
    //    and system variables are in scope.
    let glsl = format!(
        r#"// D-02: per_pixel fragment shader for MilkDrop preset.
// Reads q_vars per_pixel system vars, runs user's per_pixel_* math against
// per-pixel locals, writes q_vars back. Output color is discarded.

void main() {{
    // Per-pixel system variables — read from q_vars (CPU per_frame sets them).
    float dx = q_vars.dx;
    float dy = q_vars.dy;
    float cx = q_vars.cx;
    float cy = q_vars.cy;
    float sx = q_vars.sx;
    float sy = q_vars.sy;
    float warp = q_vars.warp;
    float zoom = q_vars.zoom;
    float rot = q_vars.rot;

    // Per-pixel locals — start at 0 (presets treat uninitialized state as 0).
    float thresh = 0.0;
    float dx_r = 0.0;
    float dy_r = 0.0;
    float rx = 0.0;
    float ry = 0.0;
    float bass_thresh = 0.0;
    float rot_residual = 0.0;
    float du = 0.0;
    float dv = 0.0;
    float dist = 0.0;
    float ang2 = 0.0;
    float mult = 0.0;
    float zm = 0.0;
    float foo = 0.0;

    // Automatically declared custom local variables
{declarations}
    // Standard pixel coordinates (project-m convention: x, y in [0,1] from uv,
    // rad = distance from center, ang = angle from center).
    float x = uv_in.x;
    float y = uv_in.y;
    float rad = sqrt((x - 0.5) * (x - 0.5) + (y - 0.5) * (y - 0.5));
    float ang = atan(y - 0.5, x - 0.5);

    // Run the user's per_pixel_* equations inline.
{body}

    // Write the (potentially modified) per_pixel system vars back to q_vars.
    // The GPU warp pass downstream reads them to displace the UV.
    q_vars.dx = dx;
    q_vars.dy = dy;
    q_vars.cx = cx;
    q_vars.cy = cy;
    q_vars.sx = sx;
    q_vars.sy = sy;
    q_vars.warp = warp;
    q_vars.zoom = zoom;
    q_vars.rot = rot;

    // Output color is unused (per_pixel is a side-effect pass).
    fragColor = vec4(0.0, 0.0, 0.0, 0.0);
}}
"#,
        declarations = declarations,
        body = body
    );

    // 3. Transpile via the same pipeline as warp/composite: q-var rewriter
    //    routes q1..q32 through `q_vars` (already in our GLSL — no-op for
    //    those references — but the rewriter is idempotent). The preamble
    //    is injected, then Naga converts GLSL → WGSL, then postprocess_wgsl
    //    cleans up. tex_wrap=true: per_pixel doesn't sample textures, so
    //    the flag has no effect on the per_pixel pass itself, but the
    //    shared preamble is the same regardless of tex_wrap.
    transpile_milkdrop(&glsl, true, false)
}

pub fn translate_milkdrop_hlsl_to_glsl(
    hlsl: &str,
    is_warp: bool,
    _tex_wrap: bool,
    preset: Option<&MilkDropPreset>,
) -> String {
    let mut trace_list = Some(Vec::new());
    let (glsl_str, mappings) =
        super::milkdrop_rewriter::translate_milkdrop_hlsl_to_glsl_tokenized_with_trace(
            hlsl,
            is_warp,
            &mut trace_list,
        );

    // Save mappings to thread-local
    super::milkdrop_rewriter::ACTIVE_SOURCE_MAPPINGS.with(|cell| {
        *cell.borrow_mut() = Some((glsl_str.clone(), mappings));
    });

    // Write trace if directory exists
    if let Some(ref list) = trace_list
        && !list.is_empty()
        && let Some(p) = preset
    {
        let log_dir = std::path::Path::new("presets/debugging/tests/milk_presets_compilation");
        if log_dir.exists() {
            let stem = p
                .path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("unknown");
            let suffix = if is_warp { "warp" } else { "comp" };
            let log_path = log_dir.join(format!("{}_{}.trace.txt", stem, suffix));
            let mut content = String::new();
            for t in list {
                content.push_str(&format!(
                    "stage={} | line={} col={} start={} end={}\n- {}\n+ {}\n\n",
                    t.stage,
                    t.span.line,
                    t.span.col,
                    t.span.start,
                    t.span.end,
                    t.original,
                    t.replacement
                ));
            }
            let _ = std::fs::write(&log_path, content);
        }
    }

    let mut glsl = apply_implicit_truncation(&glsl_str);

    // Move any global variables declared before main() into main()
    if let Some(pos) = glsl.find("void main()") {
        let decls = glsl[..pos].trim().to_string();
        let mut body = glsl[pos + "void main()".len()..].to_string();
        // D-03 q-var refactor: the `float q1 = q1_uni; ... float q32 = q32_uni;`
        // read boilerplate is GONE. The warp shader accesses q-var state
        // through the named uniform block `q_vars.q1`..`q_vars.q32` directly
        // (via the q-var rewriter applied earlier in transpile_milkdrop).
        let local_initializers = if is_warp {
            "vec2 uv_orig = uv_orig_in;\n\
             vec2 uv = uv_in;\n\
             {\n\
                 vec2 uv2 = uv - vec2(q_vars.cx, q_vars.cy);\n\
                 float c = cos(q_vars.rot);\n\
                 float s = sin(q_vars.rot);\n\
                 vec2 uv_rot = vec2(uv2.x * c - uv2.y * s, uv2.x * s + uv2.y * c);\n\
                 vec2 uv_zoom = uv_rot / q_vars.zoom;\n\
                 if (q_vars.sx != 0.0) { uv_zoom.x /= q_vars.sx; }\n\
                 if (q_vars.sy != 0.0) { uv_zoom.y /= q_vars.sy; }\n\
                 if (q_vars.warp > 0.0) {\n\
                     uv_zoom.x += sin(uv.x * 30.0 + uv.y * 25.0) * 0.002 * q_vars.warp;\n\
                     uv_zoom.y += cos(uv.x * 25.0 + uv.y * 30.0) * 0.002 * q_vars.warp;\n\
                 }\n\
                 uv = uv_zoom + vec2(q_vars.cx, q_vars.cy) - vec2(q_vars.dx, -q_vars.dy);\n\
             }\n\
             vec3 ret = vec3(0.0);\n\
             float aspectx = (resolution.x > 0.0 && resolution.y > 0.0) ? min(1.0, resolution.y / resolution.x) : 1.0;\n\
             float aspecty = (resolution.x > 0.0 && resolution.y > 0.0) ? min(1.0, resolution.x / resolution.y) : 1.0;\n\
             float rad = length((uv_orig - vec2(0.5)) * vec2(aspectx, aspecty));\n\
             float ang = atan((uv_orig.y - 0.5) * aspecty, (uv_orig.x - 0.5) * aspectx);\n".to_string()
        } else {
            "vec2 uv = uv_in;\n\
             vec2 uv_orig = uv_orig_in;\n\
             vec3 ret = vec3(0.0);\n\
             float aspectx = (resolution.x > 0.0 && resolution.y > 0.0) ? min(1.0, resolution.y / resolution.x) : 1.0;\n\
             float aspecty = (resolution.x > 0.0 && resolution.y > 0.0) ? min(1.0, resolution.x / resolution.y) : 1.0;\n\
             float rad = length((uv - vec2(0.5)) * vec2(aspectx, aspecty));\n\
             float ang = atan((uv.y - 0.5) * aspecty, (uv.x - 0.5) * aspectx);\n".to_string()
        };
        let mut global_funcs = String::new();
        let mut global_vars = String::new();
        if !decls.is_empty() {
            let mut brace_count = 0;
            let mut current_block = String::new();
            for line in decls.lines() {
                current_block.push_str(line);
                current_block.push('\n');

                brace_count += line.chars().filter(|&c| c == '{').count() as i32;
                brace_count -= line.chars().filter(|&c| c == '}').count() as i32;

                if brace_count == 0 {
                    if current_block.contains('{') {
                        global_funcs.push_str(&current_block);
                    } else {
                        global_vars.push_str(&current_block);
                    }
                    current_block.clear();
                }
            }
            if !current_block.is_empty() {
                global_vars.push_str(&current_block);
            }
        }

        let mut local_initializers_str = local_initializers;
        if !global_vars.is_empty() {
            local_initializers_str = format!("{}\n{}", local_initializers_str, global_vars);
        }

        if let Some(last_brace_pos) = body.rfind('}') {
            let (before_last_brace, after_last_brace) = body.split_at(last_brace_pos);
            body = format!(
                "{}\nfragColor = vec4(ret, 1.0);\n{}",
                before_last_brace, after_last_brace
            );
        }

        let main_func = if let Some(brace_pos) = body.find('{') {
            let (before_brace, after_brace) = body.split_at(brace_pos + 1);
            format!(
                "void main() {}{}\n{}",
                before_brace, local_initializers_str, after_brace
            )
        } else {
            format!("void main() {{\n{}\n{}", local_initializers_str, body)
        };

        if !global_funcs.is_empty() {
            glsl = format!(
                "/* Stripped custom functions:\n{}\n*/\n{}",
                global_funcs, main_func
            );
        } else {
            glsl = main_func;
        }
    }

    glsl
}

fn apply_implicit_truncation(glsl: &str) -> String {
    let mut result = String::new();

    let mut parts = Vec::new();
    let mut last = 0;
    for (idx, c) in glsl.char_indices() {
        if c == ';' {
            parts.push(&glsl[last..=idx]);
            last = idx + 1;
        }
    }
    if last < glsl.len() {
        parts.push(&glsl[last..]);
    }

    for part in parts {
        if part.trim().is_empty() {
            result.push_str(part);
            continue;
        }

        struct LookupCall {
            start: usize,
            end: usize,
            paren_start: usize,
            paren_end: usize,
        }

        let mut lookups = Vec::new();
        for cap in RE_LOOKUP.captures_iter(part) {
            let full_match = cap
                .get(0)
                .expect("lookup_parts: capture group 0 exists when regex matches");
            let paren_match = cap
                .get(2)
                .expect("lookup_parts: capture group 2 exists when regex matches");
            lookups.push(LookupCall {
                start: full_match.start(),
                end: full_match.end(),
                paren_start: paren_match.start(),
                paren_end: paren_match.end(),
            });
        }

        if lookups.is_empty() {
            result.push_str(part);
            continue;
        }

        let var_indices: Vec<usize> = RE_VAR_LOOKUP.find_iter(part).map(|m| m.start()).collect();
        let mut part_string = part.to_string();

        lookups.sort_by_key(|l| l.start);

        for (i, lookup) in lookups.iter().enumerate().rev() {
            // Skip truncation if immediately preceded by "lum("
            if lookup.start >= 4 {
                let prev_text = &part[..lookup.start];
                if prev_text.trim_end().ends_with("lum(") {
                    continue;
                }
            }

            // Skip truncation if followed by a swizzle (e.g. .x, .y, .z, .w, .r, .g, .b, .a)
            if lookup.end < part.len() {
                let next_text = &part[lookup.end..];
                if next_text.starts_with('.') {
                    let next_char = next_text.chars().nth(1);
                    if next_char.is_some_and(|c| c.is_alphabetic()) {
                        continue;
                    }
                }
            }

            let mut should_truncate = false;
            for &v_idx in &var_indices {
                if v_idx >= lookup.paren_start && v_idx < lookup.paren_end {
                    continue;
                }

                let mut valid = true;
                for (j, other) in lookups.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    if v_idx >= other.paren_start && v_idx < other.paren_end {
                        let encloses = other.start < lookup.start && other.end > lookup.end;
                        if !encloses {
                            valid = false;
                            break;
                        }
                    }
                }
                if valid {
                    should_truncate = true;
                    break;
                }
            }

            if should_truncate {
                part_string.insert_str(lookup.end, ".xy");
            }
        }

        result.push_str(&part_string);
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fft::features::AudioFeatures;
    use crate::shaders::math_engine::MathEngine;
    use crate::vis::effect_trait::VisualEffect;
    use std::path::PathBuf;

    #[test]
    fn test_milkdrop_preamble() {
        let preamble = generate_milkdrop_preamble();
        assert!(preamble.contains("float time;"));
        assert!(
            preamble.contains("} q_vars;"),
            "preamble should declare named uniform block `q_vars`, got:\n{}",
            preamble
        );
        assert!(
            preamble.contains("    float q1;\n"),
            "preamble should declare field `q1`, got:\n{}",
            preamble
        );
        assert!(
            preamble.contains("    float q32;\n"),
            "preamble should declare field `q32`, got:\n{}",
            preamble
        );
        assert!(
            !preamble.contains("q1_uni"),
            "preamble should no longer contain q1_uni (D-03 removed), got:\n{}",
            preamble
        );
        assert!(!preamble.contains("uniform sampler2D"));
    }

    #[test]
    fn test_milkdrop_functions() {
        let functions = generate_milkdrop_functions(true);
        assert!(functions.contains("vec3 GetBlur1(vec2 uv)"));
        assert!(functions.contains("texture(sampler_main, fract(uv))"));
        assert!(!functions.contains("uniform sampler2D"));

        let clamped_funcs = generate_milkdrop_functions(false);
        assert!(clamped_funcs.contains("texture(sampler_main, clamp(uv, 0.0, 1.0))"));
    }

    #[test]
    fn test_rand_preset_is_vec3() {
        // Phase 5 backlog item: hlsl_lerp preamble gap. Originally defined
        // `rand_preset vec4(0.0)` but several presets in
        // `presets/debugging/milkdrop-texture-loading/` (Forum collaboration
        // #6 / #6c1.5, hexcollie collab 8) use `rand_preset` in a vec3
        // arithmetic context (`(0.5*rand_preset + 0.5*_qa.xyz)`), which
        // Naga 29 rejects with a `vec4 + vec3` arithmetic error. Changing
        // to `vec3(0.0)` lets Naga broadcast these expressions cleanly.
        let preamble = generate_milkdrop_preamble();
        assert!(
            preamble.contains("#define rand_preset vec3(0.0)\n"),
            "rand_preset should be defined as vec3 to enable broadcasting in \
             vec3 arithmetic contexts (see Phase 5 hlsl_lerp backlog item)"
        );
        // Rovastar - Ritual Halostar uses `rand_preset.x` and `.z`, which
        // still work as `vec3.x` and `vec3.z`.
        assert!(preamble.contains("rand_preset"));
    }

    #[test]
    fn test_hlsl_lerp_float_vec3_vec3_overload() {
        // Phase 5 backlog item: shifter - liquid circuitry uses
        // `lerp(GetBlur1(uv3).z + GetBlur3(uv3).z, ret, ret)` which is
        // `lerp(float, vec3, vec3)`. Naga 29 doesn't auto-promote the
        // first arg from float to vec3, so we need an explicit overload.
        let functions = generate_milkdrop_functions(true);
        assert!(
            functions.contains("vec3 hlsl_lerp(float x, vec3 y, vec3 a)"),
            "hlsl_lerp(float, vec3, vec3) overload required for shifter - \
             liquid circuitry (Phase 5 hlsl_lerp backlog item)"
        );
    }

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

    // ── Phase 5: Texture pack detection + case-insensitive tex2D tests ──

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
    fn test_transpile_tex2d_lowercase() {
        // Phase 5: case-insensitive tex2d / tex2D rewriter. Several .milk
        // files (flexi - patternton, flexi, stahlregen + martin -
        // indoctrinutrition) use lowercase tex2d(...) which used to fail
        // with "Unknown function 'tex2d'". After Phase 5 the regex is
        // case-insensitive so both spellings compile.
        let shader = r#"
void main() {
    vec3 col = tex2d(sampler_main, uv_in);
    fragColor = vec4(col, 1.0);
}
"#;
        let res = transpile_milkdrop(shader, true, false);
        assert!(res.is_ok(), "Lowercase tex2d failed: {:?}", res.err());
    }

    #[test]
    #[allow(non_snake_case)]
    fn test_transpile_tex2D_uppercase() {
        // Baseline check that the original uppercase tex2D still works
        let shader = r#"
void main() {
    vec3 col = tex2D(sampler_main, uv_in);
    fragColor = vec4(col, 1.0);
}
"#;
        let res = transpile_milkdrop(shader, true, false);
        assert!(res.is_ok(), "Uppercase tex2D failed: {:?}", res.err());
    }

    #[test]
    fn test_transpile_milkdrop_basic() {
        let shader = r#"
void main() {
    vec3 col = tex2D(uv_in);
    col.rgb += GetBlur1(uv_in) * 0.3;
    fragColor = vec4(col, 1.0);
}
"#;
        let res = transpile_milkdrop(shader, false, false);
        assert!(res.is_ok(), "Transpilation failed: {:?}", res.err());
        let wgsl = res.unwrap();
        assert!(wgsl.contains("fn fs_main("));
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

    // ── D-05: GLSL helper overload tests ──

    #[test]
    fn test_inject_glsl_helpers_adds_functions() {
        let mut preamble = String::new();
        inject_glsl_helpers(&mut preamble);
        assert!(preamble.contains("_tviz_max_vec2_f"));
        assert!(preamble.contains("_tviz_min_vec2_f"));
        assert!(preamble.contains("_tviz_max_vec3_f"));
        assert!(preamble.contains("_tviz_min_vec3_f"));
        assert!(preamble.contains("_tviz_max_vec4_f"));
        assert!(preamble.contains("_tviz_min_vec4_f"));
        assert!(preamble.contains("_tviz_max_if"));
        assert!(preamble.contains("_tviz_min_if"));
        assert!(preamble.contains("_tviz_max_fi"));
        assert!(preamble.contains("_tviz_min_fi"));
    }

    #[test]
    fn test_rewrite_reducible_overloads() {
        // Vec2 + float
        assert_eq!(
            rewrite_reducible_overloads("void main() { vec2 a = max(vec2(0.5, 0.3), 0.2); }"),
            "void main() { vec2 a = _tviz_max_vec2_f(vec2(0.5, 0.3), 0.2); }"
        );
        assert_eq!(
            rewrite_reducible_overloads("void main() { vec2 a = max(0.5, vec2(b)); }"),
            "void main() { vec2 a = _tviz_max_f_vec2(0.5, vec2(b)); }"
        );
        assert_eq!(
            rewrite_reducible_overloads("void main() { vec2 a = min(vec2(0.5, 0.3), 0.2); }"),
            "void main() { vec2 a = _tviz_min_vec2_f(vec2(0.5, 0.3), 0.2); }"
        );
        assert_eq!(
            rewrite_reducible_overloads("void main() { vec2 a = min(0.5, vec2(b)); }"),
            "void main() { vec2 a = _tviz_min_f_vec2(0.5, vec2(b)); }"
        );

        // Vec3 + float
        assert_eq!(
            rewrite_reducible_overloads("void main() { vec3 a = max(vec3(0.5), 0.2); }"),
            "void main() { vec3 a = _tviz_max_vec3_f(vec3(0.5), 0.2); }"
        );
        assert_eq!(
            rewrite_reducible_overloads("void main() { vec3 a = max(0.5, vec3(b)); }"),
            "void main() { vec3 a = _tviz_max_f_vec3(0.5, vec3(b)); }"
        );

        // Int + float
        assert_eq!(
            rewrite_reducible_overloads("void main() { float a = max(0, b); }"),
            "void main() { float a = _tviz_max_if(0, b); }"
        );
        assert_eq!(
            rewrite_reducible_overloads("void main() { float a = max(b, 0); }"),
            "void main() { float a = _tviz_max_fi(b, 0); }"
        );

        // No-op cases
        assert_eq!(
            rewrite_reducible_overloads("void main() { float a = max(b, c); }"),
            "void main() { float a = max(b, c); }"
        );
        assert_eq!(
            rewrite_reducible_overloads("void main() { vec2 a = max(vec2(0.5), vec2(0.3)); }"),
            "void main() { vec2 a = max(vec2(0.5), vec2(0.3)); }"
        );

        // Nested
        assert_eq!(
            rewrite_reducible_overloads(
                "void main() { float a = zoom - max(0, (mid_att - 1.2)) * cos(time); }"
            ),
            "void main() { float a = zoom - _tviz_max_if(0, (mid_att - 1.2)) * cos(time); }"
        );

        // Preset 0008 per_pixel
        assert!(
            rewrite_reducible_overloads("zoom = zoom - max(0,(mid_att-1.2))*cos(time*1.4+rad*9);")
                .contains("_tviz_max_if(0,")
        );

        // Should not touch _tviz_ helpers
        assert_eq!(
            rewrite_reducible_overloads("void main() { vec2 a = _tviz_max_vec2_f(b, 0.5); }"),
            "void main() { vec2 a = _tviz_max_vec2_f(b, 0.5); }"
        );
    }

    // ── Type-aware coercion pass tests ──

    #[test]
    fn test_fix_scalar_swizzle_broadcast() {
        // float xxx → vec3(xxx)
        assert_eq!(
            fix_scalar_swizzle_broadcast(
                "float x = saturate(1.0 - v*3.0);\nret = lerp(ret, pic, x.xxx);"
            ),
            "float x = saturate(1.0 - v*3.0);\nret = lerp(ret, pic, vec3(x));"
        );
        // .yy → vec2
        assert_eq!(
            fix_scalar_swizzle_broadcast("float a = dot(n, n);\nvec2 b = a.yy;"),
            "float a = dot(n, n);\nvec2 b = vec2(a);"
        );
        // .rbg → vec3
        assert_eq!(
            fix_scalar_swizzle_broadcast("float s = sin(t);\nvec3 c = s.rbg;"),
            "float s = sin(t);\nvec3 c = vec3(s);"
        );
        // Should NOT touch vec3 variables
        assert_eq!(
            fix_scalar_swizzle_broadcast("vec3 v = tex2D(s, uv);\nret = v.xxx;"),
            "vec3 v = tex2D(s, uv);\nret = v.xxx;"
        );
        // Comma-separated float declarations
        assert_eq!(
            fix_scalar_swizzle_broadcast("float crisp, blur;\nret = max(ret, crisp.xxx);"),
            "float crisp, blur;\nret = max(ret, vec3(crisp));"
        );
    }

    #[test]
    fn test_fix_scalar_assignment_broadcast() {
        // vec3 = float literal
        assert_eq!(
            fix_scalar_assignment_broadcast("vec3 noise = 0.0;\n"),
            "vec3 noise = vec3(0.0);\n"
        );
        // vec3 = scalar variable
        assert_eq!(
            fix_scalar_assignment_broadcast("float l = lum(c);\nvec3 noise = l;\n"),
            "float l = lum(c);\nvec3 noise = vec3(l);\n"
        );
        // vec3 *= scalar (compound)
        assert_eq!(
            fix_scalar_assignment_broadcast("vec3 n = vec3(0.0);\nn *= 0.5;\n"),
            "vec3 n = vec3(0.0);\nn *= vec3(0.5);\n"
        );
        // Should NOT touch vec3 = vec3 expr
        assert_eq!(
            fix_scalar_assignment_broadcast("vec3 a = tex2D(s, uv).xyz;\n"),
            "vec3 a = tex2D(s, uv).xyz;\n"
        );
        // vec3 = scalar function with space before paren
        assert_eq!(
            fix_scalar_assignment_broadcast("vec3 noiseVal =lum (tex2D(s, uv));\n"),
            "vec3 noiseVal = vec3(lum (tex2D(s, uv)));\n"
        );
    }

    #[test]
    fn test_fix_mixed_type_comparisons() {
        // vec3 noise *= (noise >= 0.4)
        assert_eq!(
            fix_mixed_type_comparisons("vec3 noise = tex2D(s,uv).xyz;\nnoise *= (noise >= 0.4);\n"),
            "vec3 noise = tex2D(s,uv).xyz;\nnoise *= (noise >= vec3(0.4));\n"
        );
        // vec3 * float (compound)
        assert_eq!(
            fix_mixed_type_comparisons("vec3 c = tex2D(s,uv).xyz;\nc *= 2.0;\n"),
            "vec3 c = tex2D(s,uv).xyz;\nc *= vec3(2.0);\n"
        );
        // Should NOT touch vec3 * vec3
        assert_eq!(
            fix_mixed_type_comparisons("vec3 a = tex2D(s,uv).xyz;\na *= b;\n"),
            "vec3 a = tex2D(s,uv).xyz;\na *= b;\n"
        );
    }

    #[test]
    fn test_is_likely_vector_ge() {
        // Should be true: contains GetPixel
        assert!(is_likely_vector_ge("GetPixel(uv2)*c.x", 2));
        // Should be false: scalar-only expression
        assert!(!is_likely_vector_ge("0.5 + 0.5*normalize_fake", 2));
        // Should be false: starts with length() wrapping vec2
        assert!(!is_likely_vector_ge("length(uv - vec2(0.5))", 2));
        // Should be true: contains roam_cos
        assert!(is_likely_vector_ge("uv.y*hlsl_pow(1.0,8.0)*roam_cos", 4));
        // Should be false: bare variable name
        assert!(!is_likely_vector_ge("uv_in", 3));
        // Should be false: lum() wrapping tex2D (space before paren)
        assert!(!is_likely_vector_ge("lum (tex2D(s, uv))", 2));
        // Should be false: lum() wrapping tex2D (no space)
        assert!(!is_likely_vector_ge("lum(tex2D(s, uv))", 2));
        // Should be false: length wrapping vec2 expr
        assert!(!is_likely_vector_ge("length(uv - vec2(0.5))", 2));
        // Should be false: saturate() with trailing arithmetic — has vec3()
        // but we deliberately don't check vec constructors.
        assert!(!is_likely_vector_ge(
            "saturate(b1-b2)*5.40*vec3(1.0,0.7,0.3)",
            2
        ));
        // Should be false: same reason
        assert!(!is_likely_vector_ge(
            "saturate(b1-b2)*5.40*vec3(1.0,0.7,0.3)",
            3
        ));
        // Should be false: tex2D wrapped in lum (with space)
        assert!(!is_likely_vector_ge("lum (tex2D(s, uv))", 2));
        // Should be false: tex2D wrapped in lum (no space)
        assert!(!is_likely_vector_ge("lum(tex2D(s, uv))", 2));
        // Should be true: tex2D directly (vec4)
        assert!(is_likely_vector_ge("tex2D(s, uv)", 2));
        // Should be true: tex2D multiplied
        assert!(is_likely_vector_ge("tex2D(s, uv)*c.x", 2));
        // Should be false: tex2D wrapped in length
        assert!(!is_likely_vector_ge("length(tex2D(s, uv))", 2));
        // Should be false: scalar function with trailing parens matching correctly
        assert!(!is_likely_vector_ge("saturate((bass-0.9)*13.0)", 2));
    }

    #[test]
    fn test_fix_vector_truncation_trivial() {
        // float = vec3 from GetPixel → truncate with .x
        let input = "float gx1 = GetPixel(uv2)*c.x;\n";
        let expected = "float gx1 = (GetPixel(uv2)*c.x).x;\n";
        assert_eq!(fix_vector_truncation(input), expected);

        // float = scalar expression → untouched
        let input = "float t = saturate((bass-0.9)*13.0);\n";
        assert_eq!(fix_vector_truncation(input), input);

        // vec2 = vec2 → untouched
        let input = "vec2 uv = uv_in;\n";
        assert_eq!(fix_vector_truncation(input), input);

        // Re-assignment truncation
        let input = "float gx1;\ngx1 = GetPixel(uv2).x;\n";
        assert_eq!(fix_vector_truncation(input), input);
    }

    #[test]
    fn test_fix_multicomponent_swizzle_write() {
        assert_eq!(
            fix_multicomponent_swizzle_write("ret.yz = ret.x;\n"),
            "ret.y = ret.x;\nret.z = ret.x;\n"
        );
        assert_eq!(
            fix_multicomponent_swizzle_write("ret.xy = vec2(0.0);\n"),
            "ret.x = vec2(0.0);\nret.y = vec2(0.0);\n"
        );
        // Should NOT touch reads (right-hand side)
        assert_eq!(
            fix_multicomponent_swizzle_write("vec3 a = ret.xyz;\n"),
            "vec3 a = ret.xyz;\n"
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
        let contract = webgpu_milk::transpile_contract(&source);
        assert!(contract.is_ok(), "webgpu-milk contract transpile failed: {:?}", contract.err());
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
        let contract = webgpu_milk::transpile_contract(&source);
        assert!(contract.is_ok(), "webgpu-milk contract transpile failed: {:?}", contract.err());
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
            let contract = webgpu_milk::transpile_contract(&source)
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

    /// Categorize remaining failures.
    #[test]
    #[ignore]
    fn debug_invalid_store_types() {
        use std::collections::HashMap;
        let dir = std::path::Path::new("presets/debugging/milkdrop");
        let mut cats: HashMap<String, Vec<String>> = HashMap::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "milk") {
                continue;
            }
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            let preset = match super::parse_milk_file(&path) {
                Ok(p) => p,
                Err(_) => continue,
            };
            for (label, hlsl, is_warp) in [
                ("WARP", &preset.warp_shader, true),
                ("COMP", &preset.composite_shader, false),
            ] {
                let hlsl = match hlsl {
                    Some(h) => h,
                    None => continue,
                };
                let glsl =
                    super::translate_milkdrop_hlsl_to_glsl(hlsl, is_warp, false, Some(&preset));
                if let Err(e) = super::transpile_milkdrop(&glsl, false, !is_warp) {
                    let s = format!("{:?}", e);
                    let cat = if s.contains("InvalidBinaryOperandTypes") {
                        "BinaryOp"
                    } else if s.contains("LocalVariable") || s.contains("InitializerType") {
                        "LocalOrInitType"
                    } else if s.contains("InvalidIndexType") {
                        "IndexType"
                    } else if s.contains("InvalidToken") || s.contains("ExpectedToken") {
                        "Token"
                    } else if s.contains("SemanticError") {
                        if s.contains("FieldLookup") {
                            "FieldLookup"
                        } else {
                            "SemanticOther"
                        }
                    } else {
                        "Other"
                    };
                    cats.entry(cat.to_string())
                        .or_default()
                        .push(format!("{}/{}", label, name));
                }
            }
        }
        let mut sorted: Vec<_> = cats.into_iter().collect();
        sorted.sort_by_key(|b| std::cmp::Reverse(b.1.len()));
        for (c, n) in &sorted {
            println!("cat: {:30} {:3}", c, n.len());
        }
    }
}
