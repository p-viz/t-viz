use regex::Regex;
use std::sync::LazyLock;

use super::transpile::{
    WGSL_ICANAL_PREAMBLE, find_uniform_block_span, normalize_version, postprocess_wgsl,
    preprocess_for_naga,
};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ShaderToyInput {
    pub channel: usize,
    #[serde(rename = "type")]
    pub type_: String,
    pub id: Option<serde_json::Value>,
    pub filepath: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ShaderToyPass {
    pub name: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub code: String,
    #[serde(default)]
    pub inputs: Vec<ShaderToyInput>,
    #[serde(skip)]
    pub wgsl: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ShaderToyMetadata {
    pub audio_channel: usize,
    pub passes: Vec<ShaderToyPass>,
}

// ── ShaderToy-specific static regexes ──

static RE_MAIN_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bmainImage\b").expect("RE_MAIN_IMAGE: valid mainImage function pattern")
});

/// Strip circular `#define time iTime` / `#define resolution iResolution` aliases
/// that would conflict with the preamble's `#define iTime time` / `#define iResolution vec3(...)`.
/// Instead of just removing the define, we also replace all uses of the alias with the canonical name
/// so the shader continues to work with the preamble.
/// Handles suffixes like `#define resolution iResolution.xy`.
fn strip_circular_defines(glsl: &str) -> String {
    let mut result = glsl.to_string();

    // Match `#define time iTime` (with optional suffix)
    let re_time = Regex::new(r"(?m)^\s*#\s*define\s+time\s+(iTime\b.*?)\s*$").unwrap();
    if let Some(cap) = re_time.captures(&result) {
        let replacement = cap[1].to_string();
        result = re_time.replace(&result, "").to_string();
        let word_re = Regex::new(r"\btime\b").unwrap();
        result = word_re
            .replace_all(&result, replacement.as_str())
            .to_string();
    }

    // Match `#define resolution iResolution` (with optional suffix like `.xy`)
    let re_res = Regex::new(r"(?m)^\s*#\s*define\s+resolution\s+(iResolution\b.*?)\s*$").unwrap();
    if let Some(cap) = re_res.captures(&result) {
        let replacement = cap[1].to_string();
        result = re_res.replace(&result, "").to_string();
        let word_re = Regex::new(r"\bresolution\b").unwrap();
        result = word_re
            .replace_all(&result, replacement.as_str())
            .to_string();
    }

    result
}

/// Pre-expand object-like `#define NAME value` macros BEFORE Naga processing.
/// Expands macros whose value contains `;` or references iChannel, running
/// repeatedly for chained defines.
fn pre_expand_object_macros(glsl: &str) -> String {
    // Collect object-like defines (not function-like, with value containing ;)
    let re_def = Regex::new(r"(?m)^\s*#\s*define\s+(\w+)\s+(.+)$").unwrap();

    let mut result = glsl.to_string();
    for _ in 0..10 {
        let before = result.clone();
        let candidates: Vec<(String, String)> = re_def
            .captures_iter(&before)
            .filter(|c| {
                let name = c[1].trim();
                let val = c[2].trim();
                // Only expand object-like (not function-like with params)
                // and only if value contains ; or references iChannel
                (val.contains(';') || val.contains("iChannel")) && !name.contains('(')
            })
            .map(|c| (c[1].to_string(), c[2].to_string()))
            .collect();

        if candidates.is_empty() {
            break;
        }

        for (name, _) in &candidates {
            let line_re = Regex::new(&format!(
                r"(?m)^\s*#\s*define\s+{}\s+.*?$",
                regex::escape(name)
            ))
            .unwrap();
            result = line_re.replace(&result, "").to_string();
        }

        for (name, value) in &candidates {
            let word_re = Regex::new(&format!(r"\b{}\b", regex::escape(name))).unwrap();
            result = word_re.replace_all(&result, value.as_str()).to_string();
        }

        if result == before {
            break;
        }
    }
    result
}

/// Strip bare `uniform float|int|vec[234] \w+;` declarations without layout qualifiers.
/// These are not supported by Naga's GLSL frontend which requires layout(binding=X).
fn strip_bare_uniforms(glsl: &str) -> String {
    let re = Regex::new(r"(?m)^\s*uniform\s+(float|int|uint|double|vec[234]|ivec[234]|uvec[234]|dvec[234]|bvec[234]|mat[234])\s+\w+\s*;\s*\n?").unwrap();
    re.replace_all(glsl, "").to_string()
}

/// Pre-expand `#define X iChannelN` macros so that `replace_texture_calls`
/// (which looks for literal `iChannelN` patterns) can find them.
fn expand_ichannel_defines(glsl: &str) -> String {
    let re = Regex::new(r"(?m)^\s*#\s*define\s+(\w+)\s+iChannel(\d)\s*$").unwrap();
    let mut result = glsl.to_string();
    // Apply repeatedly since one define may reference another
    for _ in 0..10 {
        let before = result.clone();
        result = re.replace_all(&result, "").to_string();
        let captures: Vec<(String, String)>;
        {
            captures = re
                .captures_iter(&before)
                .map(|c| (c[1].to_string(), c[2].to_string()))
                .collect();
        }
        if captures.is_empty() {
            break;
        }
        for (name, ch) in &captures {
            let word_re = Regex::new(&format!(r"\b{}\b", regex::escape(name))).unwrap();
            result = word_re
                .replace_all(&result, &format!("iChannel{}", ch))
                .to_string();
        }
        if result == before {
            break;
        }
    }
    result
}

/// Rewrite `vec3[] cols = vec3[](a, b, c);` to explicitly sized `vec3[3] cols = vec3[3](a, b, c);`.
/// Naga does not support unsized array initializers in GLSL.
/// Handles variable names between `]` and `=`.
fn rewrite_unsized_array_initializers(glsl: &str) -> String {
    let re_norm = Regex::new(r"\b(float|int|uint|double|bool|vec[234]|ivec[234]|uvec[234]|bvec[234]|mat[234])\s+(\w+)\[\]\s*=").unwrap();
    let glsl_norm = re_norm.replace_all(glsl, "$1[] $2 =").to_string();

    let re_spaces = Regex::new(
        r"\b(float|int|uint|double|bool|vec[234]|ivec[234]|uvec[234]|bvec[234]|mat[234])\[\]\s*\(",
    )
    .unwrap();
    let glsl_norm = re_spaces.replace_all(&glsl_norm, "$1[](").to_string();

    let re = Regex::new(r"(?m)\b(float|int|uint|double|bool|vec[234]|ivec[234]|uvec[234]|bvec[234]|mat[234])\[\]\s+(\w+)\s*=\s*").unwrap();
    let mut result = glsl_norm;
    loop {
        let before = result.clone();
        let mut changed = false;
        let mut replaced = String::new();
        let mut last_end = 0;

        for cap in re.captures_iter(&before) {
            let vt = cap[1].to_string();
            let name = cap[2].to_string();
            let start = cap.get(0).unwrap().end();

            let after = &before[start..];
            if after.starts_with(&vt) && after[vt.len()..].starts_with("[](") {
                let args_start = start + vt.len() + 3;
                let mut depth = 1;
                let mut count = 1;
                let mut end_pos = None;
                for (i, ch) in before[args_start..].char_indices() {
                    match ch {
                        '(' => depth += 1,
                        ')' => {
                            depth -= 1;
                            if depth == 0 {
                                end_pos = Some(args_start + i);
                                break;
                            }
                        }
                        ',' if depth == 1 => count += 1,
                        _ => {}
                    }
                }

                if let Some(end) = end_pos {
                    let full_start = cap.get(0).unwrap().start();
                    replaced.push_str(&before[last_end..full_start]);
                    replaced.push_str(&format!("{}[{}] {} = {}[{}]", vt, count, name, vt, count));
                    replaced.push_str(&before[args_start - 1..end + 1]);
                    last_end = end + 1;
                    changed = true;
                }
            }
        }

        if !changed {
            break;
        }
        replaced.push_str(&before[last_end..]);
        result = replaced;
    }
    result
}

pub fn inject_shadertoy_preamble(glsl_source: &str) -> String {
    // Step 0: Strip circular defines that conflict with the preamble
    let no_circular = strip_circular_defines(glsl_source);

    // Step 1: Normalize version directive
    let normalized = normalize_version(&no_circular);

    // Step 2: Check for existing uniform block in the normalized shader (before preamble injection)
    // and strip it if found.
    let source_after_uniform = if let Some((start, end)) = find_uniform_block_span(&normalized) {
        let before_block = &normalized[..start];
        let after_block = &normalized[end..];

        // Remove trailing semicolons/whitespace from before_block
        let before_block = before_block.trim_end_matches(|c: char| c == ';' || c.is_whitespace());
        // Remove leading semicolons/whitespace from after_block
        let after_block = after_block.trim_start_matches(|c: char| c == ';' || c.is_whitespace());

        if after_block.is_empty() {
            before_block.to_string()
        } else {
            format!("{}\n{}", before_block, after_block)
        }
    } else {
        normalized.to_string()
    };

    let renamed = RE_MAIN_IMAGE
        .replace_all(&source_after_uniform, "shadertoy_main")
        .to_string();

    let wrapper = format!(
        "{}\n\nvoid main() {{\n    vec2 fragCoord = gl_FragCoord.xy;\n\
        for (int i = 0; i < 10; ++i) iChannelTime[i] = iTime;\n\
        shadertoy_main(fragColor, fragCoord);\n}}\n",
        renamed
    );

    format!("{}\n{}", PREAMBLE, wrapper)
}

const PREAMBLE: &str = r#"#version 440 core
layout(location = 0) out vec4 fragColor;

layout(binding = 0) uniform AudioBlock {
    float bass;
    float mid;
    float treble;
    float total_energy;
    float spectral_flux;
    int beat;
    float iTime;
    float iTimeDelta;
    vec2 resolution;
    float iAudioLevel_x;
    float iAudioLevel_y;
    float iAudio_total;
    float iDate_x;
    float iDate_y;
    float iDate_z;
    float iDate_w;
    vec4 iChannelResolution[10];
    vec4 iMouse;
    int iMouseButton;
    float iSampleRate;
    vec2 _pad;
    vec4 rand_frame;
};

#define gl_FragCoord vec4(gl_FragCoord.x * (resolution.y > 0.0 ? 1080.0 / resolution.y : 1.0), 1080.0 - gl_FragCoord.y * (resolution.y > 0.0 ? 1080.0 / resolution.y : 1.0), gl_FragCoord.z, gl_FragCoord.w)
#define iResolution vec3(resolution.y > 0.0 ? resolution * (1080.0 / resolution.y) : resolution, 0.0)
#define iFrame int(iTime * 60.0)
#define u_bass bass
#define u_mid mid
#define u_treble treble
#define u_energy total_energy
#define u_beat beat
#define iAudioLevel vec2(iAudioLevel_x, iAudioLevel_y)
#define iAudio iAudio_total
#define iDate vec4(iDate_x, iDate_y, iDate_z, iDate_w)
#define iMouse iMouse
#define iMouseButton int(iMouseButton)
#define iSampleRate iSampleRate

float iChannelTime[10];

// iChannel helper function placeholders for Naga transpiler compatibility
vec4 ichannel_sample_0(vec2 uv) { return vec4(0.0); }
vec4 ichannel_sample_0(vec3 uv) { return vec4(0.0); }
vec4 ichannel_sample_0(vec2 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_0(vec3 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_lod_0(vec2 uv, float lod) { return vec4(0.0); }
vec4 ichannel_sample_lod_0(vec3 uv, float lod) { return vec4(0.0); }
vec4 ichannel_texel_fetch_0(ivec2 uv, int lod) { return vec4(0.0); }
vec4 ichannel_sample_1(vec2 uv) { return vec4(0.0); }
vec4 ichannel_sample_1(vec3 uv) { return vec4(0.0); }
vec4 ichannel_sample_1(vec2 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_1(vec3 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_lod_1(vec2 uv, float lod) { return vec4(0.0); }
vec4 ichannel_sample_lod_1(vec3 uv, float lod) { return vec4(0.0); }
vec4 ichannel_texel_fetch_1(ivec2 uv, int lod) { return vec4(0.0); }
vec4 ichannel_sample_2(vec2 uv) { return vec4(0.0); }
vec4 ichannel_sample_2(vec3 uv) { return vec4(0.0); }
vec4 ichannel_sample_2(vec2 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_2(vec3 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_lod_2(vec2 uv, float lod) { return vec4(0.0); }
vec4 ichannel_sample_lod_2(vec3 uv, float lod) { return vec4(0.0); }
vec4 ichannel_texel_fetch_2(ivec2 uv, int lod) { return vec4(0.0); }
vec4 ichannel_sample_3(vec2 uv) { return vec4(0.0); }
vec4 ichannel_sample_3(vec3 uv) { return vec4(0.0); }
vec4 ichannel_sample_3(vec2 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_3(vec3 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_lod_3(vec2 uv, float lod) { return vec4(0.0); }
vec4 ichannel_sample_lod_3(vec3 uv, float lod) { return vec4(0.0); }
vec4 ichannel_texel_fetch_3(ivec2 uv, int lod) { return vec4(0.0); }
vec4 ichannel_sample_4(vec2 uv) { return vec4(0.0); }
vec4 ichannel_sample_4(vec3 uv) { return vec4(0.0); }
vec4 ichannel_sample_4(vec2 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_4(vec3 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_lod_4(vec2 uv, float lod) { return vec4(0.0); }
vec4 ichannel_sample_lod_4(vec3 uv, float lod) { return vec4(0.0); }
vec4 ichannel_texel_fetch_4(ivec2 uv, int lod) { return vec4(0.0); }
vec4 ichannel_sample_5(vec2 uv) { return vec4(0.0); }
vec4 ichannel_sample_5(vec3 uv) { return vec4(0.0); }
vec4 ichannel_sample_5(vec2 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_5(vec3 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_lod_5(vec2 uv, float lod) { return vec4(0.0); }
vec4 ichannel_sample_lod_5(vec3 uv, float lod) { return vec4(0.0); }
vec4 ichannel_texel_fetch_5(ivec2 uv, int lod) { return vec4(0.0); }
vec4 ichannel_sample_6(vec2 uv) { return vec4(0.0); }
vec4 ichannel_sample_6(vec3 uv) { return vec4(0.0); }
vec4 ichannel_sample_6(vec2 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_6(vec3 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_lod_6(vec2 uv, float lod) { return vec4(0.0); }
vec4 ichannel_sample_lod_6(vec3 uv, float lod) { return vec4(0.0); }
vec4 ichannel_texel_fetch_6(ivec2 uv, int lod) { return vec4(0.0); }
vec4 ichannel_sample_7(vec2 uv) { return vec4(0.0); }
vec4 ichannel_sample_7(vec3 uv) { return vec4(0.0); }
vec4 ichannel_sample_7(vec2 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_7(vec3 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_lod_7(vec2 uv, float lod) { return vec4(0.0); }
vec4 ichannel_sample_lod_7(vec3 uv, float lod) { return vec4(0.0); }
vec4 ichannel_texel_fetch_7(ivec2 uv, int lod) { return vec4(0.0); }
vec4 ichannel_sample_8(vec2 uv) { return vec4(0.0); }
vec4 ichannel_sample_8(vec3 uv) { return vec4(0.0); }
vec4 ichannel_sample_8(vec2 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_8(vec3 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_lod_8(vec2 uv, float lod) { return vec4(0.0); }
vec4 ichannel_sample_lod_8(vec3 uv, float lod) { return vec4(0.0); }
vec4 ichannel_texel_fetch_8(ivec2 uv, int lod) { return vec4(0.0); }
vec4 ichannel_sample_9(vec2 uv) { return vec4(0.0); }
vec4 ichannel_sample_9(vec3 uv) { return vec4(0.0); }
vec4 ichannel_sample_9(vec2 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_9(vec3 uv, float bias) { return vec4(0.0); }
vec4 ichannel_sample_lod_9(vec2 uv, float lod) { return vec4(0.0); }
vec4 ichannel_sample_lod_9(vec3 uv, float lod) { return vec4(0.0); }
vec4 ichannel_texel_fetch_9(ivec2 uv, int lod) { return vec4(0.0); }

mat2 inverse(mat2 m) {
    float val = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    if (abs(val) < 1e-9) return mat2(1.0, 0.0, 0.0, 1.0);
    float d = 1.0 / val;
    return mat2(
        m[1][1] * d, -m[0][1] * d,
        -m[1][0] * d, m[0][0] * d
    );
}

mat3 inverse(mat3 m) {
    float a00 = m[0][0], a01 = m[0][1], a02 = m[0][2];
    float a10 = m[1][0], a11 = m[1][1], a12 = m[1][2];
    float a20 = m[2][0], a21 = m[2][1], a22 = m[2][2];

    float b01 = a22 * a11 - a12 * a21;
    float b11 = -a22 * a10 + a12 * a20;
    float b21 = a21 * a10 - a11 * a20;

    float det = a00 * b01 + a01 * b11 + a02 * b21;
    if (abs(det) < 1e-9) return mat3(1.0);
    float idet = 1.0 / det;

    return mat3(
        b01 * idet,
        (-a22 * a01 + a02 * a21) * idet,
        (a12 * a01 - a02 * a11) * idet,
        b11 * idet,
        (a22 * a00 - a02 * a20) * idet,
        (-a12 * a00 + a02 * a10) * idet,
        b21 * idet,
        (-a21 * a00 + a01 * a20) * idet,
        (a11 * a00 - a01 * a10) * idet
    );
}

mat4 inverse(mat4 m) {
    float n11 = m[0][0], n12 = m[0][1], n13 = m[0][2], n14 = m[0][3];
    float n21 = m[1][0], n22 = m[1][1], n23 = m[1][2], n24 = m[1][3];
    float n31 = m[2][0], n32 = m[2][1], n33 = m[2][2], n34 = m[2][3];
    float n41 = m[3][0], n42 = m[3][1], n43 = m[3][2], n44 = m[3][3];

    float t11 = n23 * n34 * n42 - n24 * n33 * n42 + n24 * n32 * n43 - n22 * n34 * n43 - n23 * n32 * n44 + n22 * n33 * n44;
    float t12 = n14 * n33 * n42 - n13 * n34 * n42 - n14 * n32 * n43 + n12 * n34 * n43 + n13 * n32 * n44 - n12 * n33 * n44;
    float t13 = n13 * n24 * n42 - n14 * n23 * n42 + n14 * n22 * n43 - n12 * n24 * n43 - n13 * n22 * n44 + n12 * n23 * n44;
    float t14 = n14 * n23 * n32 - n13 * n24 * n32 - n14 * n22 * n33 + n12 * n24 * n33 + n13 * n22 * n34 - n12 * n23 * n34;

    float det = n11 * t11 + n21 * t12 + n31 * t13 + n41 * t14;
    if (abs(det) < 1e-9) return mat4(1.0);
    float idet = 1.0 / det;

    vec4 col0 = vec4(t11, t12, t13, t14) * idet;
    vec4 col1 = vec4(
        n24 * n33 * n41 - n23 * n34 * n41 - n24 * n31 * n43 + n21 * n34 * n43 + n23 * n31 * n44 - n21 * n33 * n44,
        n13 * n34 * n41 - n14 * n33 * n41 + n14 * n31 * n43 - n11 * n34 * n43 - n13 * n31 * n44 + n11 * n33 * n44,
        n14 * n23 * n41 - n13 * n24 * n41 - n14 * n21 * n43 + n11 * n24 * n43 + n13 * n21 * n44 - n11 * n23 * n44,
        n13 * n24 * n31 - n14 * n23 * n31 + n14 * n21 * n33 - n11 * n24 * n33 - n13 * n21 * n34 + n11 * n23 * n34
    ) * idet;
    vec4 col2 = vec4(
        n22 * n34 * n41 - n24 * n32 * n41 + n24 * n31 * n42 - n21 * n34 * n42 - n22 * n31 * n44 + n21 * n32 * n44,
        n14 * n32 * n41 - n12 * n34 * n41 - n14 * n31 * n42 + n11 * n34 * n42 + n12 * n31 * n44 - n11 * n32 * n44,
        n12 * n24 * n41 - n14 * n22 * n41 + n14 * n21 * n42 - n11 * n24 * n42 - n12 * n21 * n44 + n11 * n22 * n44,
        n14 * n22 * n31 - n12 * n24 * n31 - n14 * n21 * n32 + n11 * n24 * n32 + n12 * n21 * n34 - n11 * n22 * n34
    ) * idet;
    vec4 col3 = vec4(
        n23 * n32 * n41 - n22 * n33 * n41 - n23 * n31 * n42 + n21 * n33 * n42 + n22 * n31 * n43 - n21 * n32 * n43,
        n12 * n33 * n41 - n13 * n32 * n41 + n13 * n31 * n42 - n11 * n33 * n42 - n12 * n31 * n43 + n11 * n32 * n43,
        n13 * n22 * n41 - n12 * n23 * n41 - n13 * n21 * n42 + n11 * n23 * n42 + n12 * n21 * n43 - n11 * n22 * n43,
        n12 * n23 * n31 - n13 * n22 * n31 + n13 * n21 * n32 - n11 * n23 * n32 - n12 * n21 * n33 + n11 * n22 * n33
    ) * idet;

    return mat4(col0, col1, col2, col3);
}
"#;

/// WGSL preamble with iChannel texture+sampler bindings.
/// Naga's GLSL frontend doesn't support sampler2D declarations,
/// so we inject these bindings directly into the WGSL output.
pub fn transpile_preset(source: &str) -> Result<String, String> {
    // ShaderToy-specific preprocessing:
    // 1. Pre-expand object-like macros (with ; in body) BEFORE Naga processing
    let expanded_macros = pre_expand_object_macros(source);
    // 2. Strip bare uniform declarations (Naga requires layout(binding=X))
    let no_bare = strip_bare_uniforms(&expanded_macros);
    // 3. Strip circular #define time iTime / #define resolution iResolution
    let no_circ = strip_circular_defines(&no_bare);
    // 4. Pre-expand #define X iChannelN so texture call replacement can find them
    let expanded = expand_ichannel_defines(&no_circ);
    // 5. Rewrite unsized array initializers vec3[] -> vec3[N]
    let fixed_arrays = rewrite_unsized_array_initializers(&expanded);
    // 6. Strip sampler2D forward declarations (resolve_sampler2d_parameters
    //    double-processes them alongside the function def, corrupting args)
    let no_fwd = {
        let mut s = String::new();
        for line in fixed_arrays.lines() {
            let t = line.trim();
            if t.ends_with(");") && t.contains("sampler2D") && !t.contains('=') {
                s.push('\n');
                continue;
            }
            s.push_str(line);
            s.push('\n');
        }
        s
    };
    let no_inverse = no_fwd;

    let normalized = normalize_version(&no_inverse);
    let injected = inject_shadertoy_preamble(&normalized);
    let preprocessed = preprocess_for_naga(&injected);
    let wgsl = match super::transpile::glsl_to_wgsl(&preprocessed) {
        Ok(w) => w,
        Err(e) => {
            tracing::trace!("--- PREPROCESSED GLSL ---");
            for (i, line) in preprocessed.lines().enumerate() {
                tracing::trace!("{:4}: {}", i + 1, line);
            }
            tracing::trace!("-------------------------");
            return Err(e);
        }
    };
    let wgsl = postprocess_wgsl(&wgsl);
    // Prepend iChannel bindings (Naga can't handle sampler2D in GLSL)
    Ok(format!("{}\n{}", WGSL_ICANAL_PREAMBLE, wgsl))
}

pub fn has_shadertoy_entry_point(glsl_source: &str) -> bool {
    glsl_source.contains("mainImage(") && glsl_source.contains("fragCoord")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::transpile::{
        check_compatibility, detect_ichannel_references, normalize_version,
    };

    #[test]
    fn test_transpile_preset() {
        let zip_path =
            std::path::Path::new("presets/shadertoy/fpiaggio - TL  Light saber fight.zip");
        if zip_path.exists() {
            let shader_source = crate::shaders::loader::read_shader_source(zip_path).unwrap();
            let code = shader_source.source;
            let result = transpile_preset(&code);
            if let Err(e) = result {
                panic!("FAILED TO TRANSPILE LIGHT SABER ZIP: {}", e);
            }
        }

        let dir = std::path::Path::new("presets/shadertoy/testing");
        if !dir.exists() {
            return;
        }

        fn find_files(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            if dir.is_dir()
                && let Ok(entries) = std::fs::read_dir(dir)
            {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        find_files(&path, files);
                    } else {
                        let ext = path.extension().and_then(|s| s.to_str());
                        if ext == Some("glsl") || ext == Some("json") {
                            files.push(path);
                        }
                    }
                }
            }
        }

        let mut paths = Vec::new();
        find_files(dir, &mut paths);

        let mut errors = Vec::new();
        for path in paths {
            println!("TEST TRANSPILING SHADERTOY PRESET: {:?}", path);
            let mut shader_source = match crate::shaders::loader::read_shader_source(&path) {
                Ok(s) => s,
                Err(e) => {
                    errors.push((path.display().to_string(), format!("read: {}", e)));
                    continue;
                }
            };

            if let Some(ref mut st_meta) = shader_source.shadertoy_metadata {
                let common_code = st_meta
                    .passes
                    .iter()
                    .find(|p| p.type_ == "common")
                    .map(|p| p.code.clone())
                    .unwrap_or_default();

                for pass in &mut st_meta.passes {
                    if pass.type_ == "common" || pass.type_ == "sound" {
                        continue;
                    }
                    let combined_code = if common_code.is_empty() {
                        pass.code.clone()
                    } else {
                        format!("{}\n{}", common_code, pass.code)
                    };
                    if let Err(diag) =
                        crate::shaders::transpile::check_compatibility(&combined_code, false)
                    {
                        errors.push((
                            format!("{} pass '{}'", path.display(), pass.name),
                            format!("compatibility check: {}", diag.human_readable()),
                        ));
                        continue;
                    }
                    let source_with_isf = crate::shaders::isf::inject_isf_uniforms(&combined_code);
                    match transpile_preset(&source_with_isf) {
                        Ok(_) => {}
                        Err(e) => {
                            errors.push((
                                format!("{} pass '{}'", path.display(), pass.name),
                                format!("transpilation: {}", e),
                            ));
                        }
                    }
                }
            } else {
                let source_with_isf =
                    crate::shaders::isf::inject_isf_uniforms(&shader_source.source);
                match transpile_preset(&source_with_isf) {
                    Ok(_) => {}
                    Err(e) => {
                        errors.push((path.display().to_string(), format!("transpilation: {}", e)));
                    }
                }
            }
        }

        for (name, reason) in &errors {
            eprintln!("Shadertoy compile failure: {} -> {}", name, reason);
        }
        assert!(
            errors.is_empty(),
            "{} Shadertoy presets failed transpilation",
            errors.len()
        );
    }

    #[test]
    fn test_normalize_version() {
        let es300 = normalize_version("#version 300 es\nvoid main() {}");
        assert!(es300.contains("#version 440 core"));

        let desktop = normalize_version("#version 450 core\nvoid main() {}");
        assert!(desktop.contains("#version 440 core"));

        let no_directive = normalize_version("void main() {}");
        assert_eq!(no_directive, "void main() {}");
    }

    #[test]
    fn test_inject_shadertoy_preamble_renames_main_image() {
        let src = "void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    fragColor = vec4(1.0);
}";
        let result = inject_shadertoy_preamble(src);
        assert!(result.contains("shadertoy_main("));
        assert!(!result.contains("mainImage("));
    }

    #[test]
    fn test_has_shadertoy_entry_point_true() {
        assert!(has_shadertoy_entry_point(
            "void mainImage(out vec4 c, in vec2 fragCoord) {}"
        ));
    }

    #[test]
    fn test_has_shadertoy_entry_point_false() {
        assert!(!has_shadertoy_entry_point("void main() {}"));
        assert!(!has_shadertoy_entry_point("void mainImage() {}"));
        assert!(!has_shadertoy_entry_point(
            "void someFunc(out vec4 c, in vec2 p) {}"
        ));
    }

    #[test]
    fn test_check_compatibility() {
        let clean = "#version 440 core\nvoid main() {}";
        assert!(check_compatibility(clean, false).is_ok());

        let with_channel = "#version 440 core\nuniform sampler2D iChannel0;\nvoid main() {}";
        assert!(check_compatibility(with_channel, false).is_ok());

        let with_sampler = "#version 440 core\nuniform sampler2D mySampler;\nvoid main() {}";
        assert!(check_compatibility(with_sampler, false).is_ok());

        let with_texture = "#version 440 core\nvoid main() { texture(s, v); }";
        assert!(check_compatibility(with_texture, false).is_ok());

        let es300 = "#version 300 es\nprecision mediump float;\nvoid main() {}";
        assert!(check_compatibility(es300, false).is_ok());
    }

    #[test]
    fn test_check_compatibility_swizzle_operator() {
        let bad1 = "void main() { p.xz *= rot1; }";
        let bad2 = "void main() { v.xy += offset; }";
        let bad3 = "void main() { color.rgb /= divisor; }";
        assert!(check_compatibility(bad1, false).is_ok());
        assert!(check_compatibility(bad2, false).is_ok());
        assert!(check_compatibility(bad3, false).is_ok());
        assert!(check_compatibility(bad1, true).is_ok());
        assert!(check_compatibility(bad2, true).is_ok());
        assert!(check_compatibility(bad3, true).is_ok());
    }

    #[test]
    fn test_check_compatibility_matrix_construction() {
        let bad = "void main() { p.xyz *= mat3(cos(t * 0.15 + vec9(0))); }";
        let good = "void main() { p.xyz *= mat3(m.xyz, m.yzw, m.zwx); }";
        assert!(check_compatibility(bad, false).is_ok());
        assert!(check_compatibility(good, false).is_ok());
    }

    #[test]
    fn test_check_compatibility_scalar_vector_modulo() {
        let bad1 = "void main() { ivec2 u; u % 1024; }";
        let bad2 = "void main() { vec2 uv; uv % 2; }";
        let bad3 = "void main() { ivec2(1) % 1024; }";
        let good1 = "void main() { int c; c % 18; }";
        let good2 = "void main() { ivec2 u; u % ivec2(1024); }";
        assert!(check_compatibility(bad1, false).is_ok());
        assert!(check_compatibility(bad2, false).is_ok());
        assert!(check_compatibility(bad3, false).is_ok());
        assert!(check_compatibility(good1, false).is_ok());
        assert!(check_compatibility(good2, false).is_ok());
    }

    #[test]
    fn test_inject_shadertoy_preamble_strips_placeholder_uniform_block() {
        let src = r#"#version 300 es
uniform AudioBlock {
    float bass;
    float mid;
    float treble;
};
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    fragColor = vec4(bass, mid, treble, 1.0);
}"#;
        let result = inject_shadertoy_preamble(src);
        let count = result.matches("uniform AudioBlock").count();
        assert_eq!(
            count, 1,
            "uniform AudioBlock should only be defined once in the output"
        );
    }

    #[test]
    fn test_detect_ichannel() {
        // Single
        let src = "void main() { vec4 c = texture(iChannel0, uv); }";
        assert_eq!(detect_ichannel_references(src), vec![0]);

        // Multiple
        let src2 = "void main() {
            vec4 a = texture(iChannel0, uv);
            vec4 b = texture(iChannel2, uv);
            vec4 c = texture(iChannel5, uv);
        }";
        assert_eq!(detect_ichannel_references(src2), vec![0, 2, 5]);

        // None
        let src3 = "void main() { fragColor = vec4(1.0); }";
        assert_eq!(detect_ichannel_references(src3), Vec::<usize>::new());

        // Dedup
        let src4 = "void main() {
            texture(iChannel0, uv);
            texture(iChannel0, uv);
            texture(iChannel1, uv);
        }";
        assert_eq!(detect_ichannel_references(src4), vec![0, 1]);

        // Invalid index
        let src5 = "void main() { texture(iChannel10, uv); }";
        assert_eq!(detect_ichannel_references(src5), Vec::<usize>::new());
    }

    #[test]
    fn test_transpile_preset_ichannel() {
        // Basic iChannel passthrough
        let src = r#"void mainImage(out vec4 fragColor, in vec2 fragCoord) {
            vec2 uv = fragCoord / vec2(100.0);
            fragColor = texture(iChannel0, uv);
        }"#;
        let result = transpile_preset(src);
        assert!(
            result.is_ok(),
            "Transpile with iChannel should succeed: {:?}",
            result.err()
        );
        let wgsl = result.unwrap();
        assert!(
            wgsl.contains("iChannel0"),
            "WGSL should reference iChannel0 texture"
        );
        assert!(
            wgsl.contains("fn fs_main("),
            "WGSL should contain fragment shader entry point"
        );
        assert!(
            wgsl.contains("textureSample(iChannel0, iChannelSampler0, uv)"),
            "WGSL did not contain expected textureSample:\n{}",
            wgsl
        );

        // Multiple iChannels with textureLod
        let src2 = r#"void mainImage(out vec4 fragColor, in vec2 fragCoord) {
            vec2 uv = fragCoord / vec2(100.0);
            vec4 col1 = texture(iChannel0, uv + vec2(0.1, 0.2));
            vec4 col2 = texture(iChannel0, uv * 2.0);
            vec4 col3 = textureLod(iChannel1, uv, 2.0);
            fragColor = col1 + col2 + col3;
        }"#;
        let result2 = transpile_preset(src2);
        assert!(
            result2.is_ok(),
            "Transpile with multiple iChannels failed: {:?}",
            result2.err()
        );
        let wgsl2 = result2.unwrap();
        assert!(wgsl2.contains("textureSample(iChannel0, iChannelSampler0, "));
        assert!(wgsl2.contains("textureSampleLevel(iChannel1, iChannelSampler1, "));
    }

    #[test]
    fn test_shadertoy_presets_compilation() {
        use crate::vis::VisualEffect;
        let dir = std::path::Path::new("presets/shadertoy/testing");
        if !dir.exists() {
            return;
        }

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

        fn find_files(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            if dir.is_dir()
                && let Ok(entries) = std::fs::read_dir(dir)
            {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        find_files(&path, files);
                    } else {
                        let ext = path.extension().and_then(|s| s.to_str());
                        if ext == Some("glsl") || ext == Some("json") {
                            files.push(path);
                        }
                    }
                }
            }
        }

        let mut paths = Vec::new();
        find_files(dir, &mut paths);

        let mut compiled_count = 0;
        let mut errors: Vec<(String, String)> = Vec::new();
        for path in paths {
            let ext = path.extension().and_then(|s| s.to_str());

            if ext == Some("glsl") || ext == Some("json") {
                let mut shader_source = match super::super::loader::read_shader_source(&path) {
                    Ok(s) => s,
                    Err(e) => {
                        errors.push((path.display().to_string(), format!("read: {}", e)));
                        continue;
                    }
                };

                if let (true, Some(dev), Some(q)) = (has_gpu, device.as_ref(), queue.as_ref()) {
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
                    match super::super::loader::load_shader_as_effect(
                        &mut shader_source,
                        dev,
                        &render_config,
                    ) {
                        Ok(mut effect) => {
                            println!(
                                "Preset: {:?} -> metadata: {:?}",
                                path.file_name().unwrap(),
                                shader_source.shadertoy_metadata
                            );

                            let features = crate::fft::features::AudioFeatures {
                                bass: 1.0,
                                mid: 1.0,
                                treble: 1.0,
                                total_energy: 1.0,
                                bins: [0.5; 512],
                                waveform: [0.5; 512],
                                ..Default::default()
                            };

                            let audio_texture = crate::renderer::texture::create_audio_texture(dev);
                            audio_texture.write_combined_data(
                                q,
                                &features.bins,
                                &features.bins,
                                &features.waveform,
                            );

                            effect.update(q, &features, 1.0, 0.016, (800, 600));
                            effect.bind_audio_texture(
                                dev,
                                &audio_texture.view,
                                &audio_texture.view,
                                &audio_texture.view,
                            );

                            let render_target = crate::renderer::texture::create_render_texture(
                                dev,
                                &render_config,
                            );
                            let mut encoder =
                                dev.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                    label: None,
                                });
                            effect.render(&mut encoder, &render_target.view, None, None);

                            let (readback_buffer, padded_bytes_per_row) =
                                crate::renderer::texture::create_readback_buffer(dev, 800, 600);
                            crate::renderer::texture::copy_texture_to_readback_buffer(
                                &mut encoder,
                                &render_target.texture,
                                &readback_buffer,
                                800,
                                600,
                                padded_bytes_per_row,
                            );

                            q.submit(std::iter::once(encoder.finish()));

                            let buffer_slice = readback_buffer.slice(..);
                            let (tx, rx) = std::sync::mpsc::channel();
                            buffer_slice.map_async(wgpu::MapMode::Read, move |result| {
                                let _ = tx.send(result);
                            });
                            let _ = dev.poll(wgpu::PollType::Wait {
                                submission_index: None,
                                timeout: None,
                            });
                            rx.recv().unwrap().unwrap();

                            let data = buffer_slice.get_mapped_range();
                            let mut all_black = true;
                            for &byte in data.iter() {
                                if byte != 0 {
                                    all_black = false;
                                    break;
                                }
                            }
                            println!(
                                "Testing compilation and render of: {:?} -> all_black: {}",
                                path.file_name().unwrap(),
                                all_black
                            );
                        }
                        Err(e) => {
                            errors.push((path.display().to_string(), format!("compile: {}", e)));
                        }
                    }
                }
                compiled_count += 1;
            }
        }
        if compiled_count == 0 && errors.is_empty() {
            return;
        }
        for (name, reason) in &errors {
            eprintln!("ShaderToy preset FAIL: {} -> {}", name, reason);
        }
        assert!(
            errors.is_empty(),
            "{} ShaderToy preset(s) failed compilation",
            errors.len()
        );
    }
}
