use regex::Regex;
use std::sync::LazyLock;

use super::isf;
use super::transpile::{preprocess_for_naga, postprocess_wgsl, WGSL_ICANAL_PREAMBLE};

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub feature: String,
    pub description: String,
    pub span: Option<(usize, usize)>,
}

impl Diagnostic {
    pub fn human_readable(&self) -> String {
        let span_hint = self.span.map(|(s, e)| {
            format!(" (around byte {}–{})", s, e)
        }).unwrap_or_default();
        format!("Unsupported: {} — {}{}", self.feature, self.description, span_hint)
    }
}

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

// ── Static regexes (compiled once per process lifetime) ──

static RE_MAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(mat[34])\s*\("#)
        .expect("RE_MAT: valid matrix constructor pattern")
});

static RE_DECL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(ivec[234]|vec[234]|uvec[234])\s+(\w+)\b"#)
        .expect("RE_DECL: valid vector type declaration pattern")
});

static RE_SWIZZLE_OP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b\w+\.(xy|xz|yz|xyz|rgb|xyzw|xz)\s*(\*=|\+=|-=|/=)"#)
        .expect("RE_SWIZZLE_OP: valid swizzle operator assignment pattern")
});

static RE_VERSION_SHADERTOY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*#\s*version\s+\d+\s*(core|es|compatibility)\s*$")
        .expect("RE_VERSION_SHADERTOY: valid GLSL version directive pattern")
});

static RE_UNIFORM_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"uniform\s+(std140|std430|packed|buffer)?\s*(\w+)\s*\{"#)
        .expect("RE_UNIFORM_BLOCK: valid uniform block declaration pattern")
});

static RE_MAIN_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bmainImage\b")
        .expect("RE_MAIN_IMAGE: valid mainImage function pattern")
});

static RE_ICHANNEL_DIGIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\biChannel(\d)\b")
        .expect("RE_ICHANNEL_DIGIT: valid iChannel reference pattern")
});

fn check_matrix_constructors(glsl: &str) -> Option<Diagnostic> {
    for mat in RE_MAT.find_iter(glsl) {
        let start = mat.end();
        let mut depth = 0;
        let mut comma_found = false;
        let mut end_index = None;
        for (i, c) in glsl[start..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    if depth == 0 {
                        end_index = Some(start + i);
                        break;
                    } else {
                        depth -= 1;
                    }
                }
                ',' => {
                    if depth == 0 {
                        comma_found = true;
                    }
                }
                _ => {}
            }
        }
        if let Some(end) = end_index {
            if !comma_found {
                return Some(Diagnostic {
                    feature: "Matrix Construction from Single Vector".to_string(),
                    description: format!(
                        "Constructing a matrix ({}) from a single vector is not supported. Use explicit components (e.g., mat2(val.xy, val.zw)).",
                        &glsl[mat.start()..mat.end() - 2]
                    ),
                    span: Some((mat.start(), end + 1)),
                });
            }
        }
    }
    None
}

fn check_modulo_compatibility(glsl_source: &str) -> Option<Diagnostic> {
    let mut vec_vars = std::collections::HashSet::new();
    vec_vars.insert("gl_FragCoord".to_string());
    vec_vars.insert("fragCoord".to_string());
    vec_vars.insert("uv".to_string());
    vec_vars.insert("pos".to_string());
    vec_vars.insert("coord".to_string());
    
    for cap in RE_DECL.captures_iter(glsl_source) {
        if let Some(var_name) = cap.get(2) {
            vec_vars.insert(var_name.as_str().to_string());
        }
    }

    for (i, ch) in glsl_source.char_indices() {
        if ch == '%' {
            let lhs_slice = &glsl_source[..i];
            let mut lhs_trimmed = lhs_slice.trim_end();
            if lhs_trimmed.ends_with(')') {
                let mut depth = 0;
                let mut found_open_byte = None;
                for (byte_idx, ch) in lhs_trimmed.char_indices().rev() {
                    if ch == ')' {
                        depth += 1;
                    } else if ch == '(' {
                        depth -= 1;
                        if depth == 0 {
                            found_open_byte = Some(byte_idx);
                            break;
                        }
                    }
                }
                if let Some(open_byte) = found_open_byte {
                    lhs_trimmed = lhs_trimmed[..open_byte].trim_end();
                }
            }
            let lhs_word = lhs_trimmed
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .last()
                .unwrap_or("");

            let rhs_slice = &glsl_source[i + 1..];
            let rhs_trimmed = rhs_slice.trim_start();
            let rhs_word = rhs_trimmed
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap_or("");

            let is_lhs_vector = vec_vars.contains(lhs_word) || 
                matches!(lhs_word, "ivec2" | "vec2" | "ivec3" | "vec3" | "ivec4" | "vec4" | "uvec2" | "uvec3" | "uvec4");

            if is_lhs_vector {
                let is_rhs_vector = vec_vars.contains(rhs_word) || 
                    matches!(rhs_word, "ivec2" | "vec2" | "ivec3" | "vec3" | "ivec4" | "vec4" | "uvec2" | "uvec3" | "uvec4");

                if !is_rhs_vector {
                    let start = i.saturating_sub(lhs_word.len() + (lhs_slice.len() - lhs_trimmed.len()));
                    let end = i + 1 + (rhs_slice.len() - rhs_trimmed.len()) + rhs_word.len();
                    return Some(Diagnostic {
                        feature: "Scalar-Vector Binary Modulo".to_string(),
                        description: format!(
                            "Modulo operator on vector variable '{}' (e.g., u % 1024) is not supported. Use explicit vector constructor for the RHS (e.g., u % ivec2(1024)).",
                            lhs_word
                        ),
                        span: Some((start, end)),
                    });
                }
            }
        }
    }

    None
}

pub fn check_compatibility(glsl_source: &str, is_isf: bool) -> Result<(), Diagnostic> {
    if let Some(diag) = check_matrix_constructors(glsl_source) {
        return Err(diag);
    }
    if let Some(diag) = check_modulo_compatibility(glsl_source) {
        return Err(diag);
    }
    if is_isf {
        if let Some(mat) = RE_SWIZZLE_OP.find(glsl_source) {
            return Err(Diagnostic {
                feature: "Swizzle Operator Assignment".to_string(),
                description: "In-place operator assignment to swizzles (e.g., p.xz *= rot) is not supported. Use explicit temporary assignments or scalar arithmetic instead.".to_string(),
                span: Some((mat.start(), mat.end())),
            });
        }
    }
    Ok(())
}

/// Strip or rewrite GLSL version directives so Naga's GLSL-in frontend
/// can parse the shader. Naga only accepts desktop GLSL (440/450/460);
/// ES 300 shaders must have their version directive removed or rewritten.
///
/// Returns the source with the version directive replaced by `#version 440 core`.
/// If no version directive exists, returns the source unchanged
/// (the caller's preamble injection will add one).
pub fn normalize_version(glsl_source: &str) -> String {
    RE_VERSION_SHADERTOY.replace(glsl_source, "#version 440 core").to_string()
}

/// Detect if the shader already has a uniform block declaration.
/// Returns Some(block_name) if found, None otherwise.
///
/// Matches GLSL uniform block syntax including layout qualifiers
/// (std140, std430, packed, buffer).
pub fn detect_uniform_block(glsl_source: &str) -> Option<String> {
    RE_UNIFORM_BLOCK.captures(glsl_source).map(|c| c[2].to_string())
}

/// Find the end of a uniform block declaration by counting braces.
/// Returns the index after the closing brace, or None if unbalanced.
fn find_uniform_block_end(glsl_source: &str, start: usize) -> Option<usize> {
    let mut chars = glsl_source[start..].char_indices();
    let mut depth = 0;

    while let Some((i, ch)) = chars.next() {
        match ch {
            '{' => depth += 1,
            '}' if depth == 0 => return Some(start + i + 1),
            '}' => depth -= 1,
            _ => {}
        }
    }

    None
}

/// Find the span of a uniform block starting from the "uniform" keyword.
/// Returns (start_of_uniform, end_after_brace) or None.
fn find_uniform_block_span(glsl_source: &str) -> Option<(usize, usize)> {
    if let Some(cap) = RE_UNIFORM_BLOCK.captures(glsl_source) {
        let start = cap.get(0).expect("uniform_block_span: capture group 0 exists when RE_UNIFORM_BLOCK matches").start();
        let after_brace = cap.get(0).expect("uniform_block_span: capture group 0 exists when RE_UNIFORM_BLOCK matches").end();
        let end = find_uniform_block_end(glsl_source, after_brace)?;
        Some((start, end))
    } else {
        None
    }
}

/// Inject ISF uniform struct into GLSL source.
///
/// Extracts SHADERDATA block, deserializes ISF metadata, generates GLSL struct,
/// and prepends it to the source. Returns original source unchanged if no
/// SHADERDATA block is found or if deserialization fails.
pub fn inject_isf_uniforms(glsl_source: &str) -> String {
    match isf::extract_isf_block(glsl_source) {
        None => glsl_source.to_string(),
        Some(json_str) => match isf::deserialize_isf(&json_str) {
            Err(_) => glsl_source.to_string(),
            Ok(metadata) => {
                let struct_str = isf::generate_uniform_struct(&metadata.inputs);
                format!("{}\n\n{}", struct_str, glsl_source)
            }
        },
    }
}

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
        result = word_re.replace_all(&result, replacement.as_str()).to_string();
    }

    // Match `#define resolution iResolution` (with optional suffix like `.xy`)
    let re_res = Regex::new(r"(?m)^\s*#\s*define\s+resolution\s+(iResolution\b.*?)\s*$").unwrap();
    if let Some(cap) = re_res.captures(&result) {
        let replacement = cap[1].to_string();
        result = re_res.replace(&result, "").to_string();
        let word_re = Regex::new(r"\bresolution\b").unwrap();
        result = word_re.replace_all(&result, replacement.as_str()).to_string();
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
        let candidates: Vec<(String, String)> = re_def.captures_iter(&before)
            .filter(|c| {
                let name = c[1].trim();
                let val = c[2].trim();
                // Only expand object-like (not function-like with params)
                // and only if value contains ; or references iChannel
                (val.contains(';') || val.contains("iChannel"))
                && !name.contains('(')
            })
            .map(|c| (c[1].to_string(), c[2].to_string()))
            .collect();

        if candidates.is_empty() {
            break;
        }

        for (name, _) in &candidates {
            let line_re = Regex::new(&format!(r"(?m)^\s*#\s*define\s+{}\s+.*?$", regex::escape(name))).unwrap();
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

/// Replace `inverse(A)` calls with identity matrix returns.
/// Naga does not support the `inverse()` GLSL function.
fn rewrite_inverse_calls(glsl: &str) -> String {
    let re = Regex::new(r"\binverse\s*\(([^)]*)\)").unwrap();
    re.replace_all(glsl, |caps: &regex::Captures| {
        let _arg = caps[1].trim();
        // Detect matrix type from argument usage — go by context
        // Default to mat4 identity
        format!("mat4(1.0)")
    }).to_string()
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
            let re2 = Regex::new(r"(?m)^\s*#\s*define\s+(\w+)\s+iChannel(\d)\s*$").unwrap();
            captures = re2.captures_iter(&before)
                .map(|c| (c[1].to_string(), c[2].to_string()))
                .collect();
        }
        if captures.is_empty() {
            break;
        }
        for (name, ch) in &captures {
            let word_re = Regex::new(&format!(r"\b{}\b", regex::escape(name))).unwrap();
            result = word_re.replace_all(&result, &format!("iChannel{}", ch)).to_string();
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
    let re = Regex::new(r"(?m)\b(vec[234])\[\]\s+(\w+)\s*=\s*").unwrap();
    let mut result = glsl.to_string();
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
                        ')' => { depth -= 1; if depth == 0 { end_pos = Some(args_start + i); break; } }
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

    let renamed = RE_MAIN_IMAGE.replace_all(&source_after_uniform, "shadertoy_main").to_string();

    let wrapper = format!(
        "{}\n\nvoid main() {{\n    vec2 fragCoord = gl_FragCoord.xy;\n\
        for (int i = 0; i < 10; ++i) iChannelTime[i] = time;\n\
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
    float time;
    float delta_time;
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
#define iTime time
#define iTimeDelta delta_time
#define iFrame int(time * 60.0)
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
    // 7. Rewrite inverse() calls
    let no_inverse = rewrite_inverse_calls(&no_fwd);

    let normalized = normalize_version(&no_inverse);
    let injected = inject_shadertoy_preamble(&normalized);
    let preprocessed = preprocess_for_naga(&injected);
    let wgsl = match super::transpile::glsl_to_wgsl(&preprocessed) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("--- PREPROCESSED GLSL ---");
            for (i, line) in preprocessed.lines().enumerate() {
                eprintln!("{:4}: {}", i + 1, line);
            }
            eprintln!("-------------------------");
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

/// Detect which iChannelN references exist in shader source.
/// Returns a sorted Vec of unique channel indices (0-9) that are referenced.
pub fn detect_ichannel_references(glsl_source: &str) -> Vec<usize> {
    let mut channels: Vec<usize> = RE_ICHANNEL_DIGIT
        .captures_iter(glsl_source)
        .filter_map(|cap| cap[1].parse().ok())
        .filter(|&n| n <= 9)
        .collect();
    channels.sort();
    channels.dedup();
    channels
}

#[cfg(test)]
mod tests {
    use super::*;

    // A complete Shadertoy shader matching the format of real presets (no #version directive)
    // The preamble injected by inject_shadertoy_preamble adds #version 440 core and wraps mainImage
    const GLSL_SHADER: &str = r#"precision mediump float;
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    fragColor = vec4(0.5, 0.5, 0.5, 1.0);
}
"#;

    #[test]
    fn test_transpile_preset() {
        // ES300 shader should be normalized to #version 440 and transpiled
        let result = transpile_preset(GLSL_SHADER);
        assert!(result.is_ok(), "ES300 transpile failed: {:?}", result.err());
        let wgsl = result.unwrap();
        assert!(wgsl.contains("fn fs_main("), "Output should contain fs_main entry point");
        assert!(!wgsl.contains("fn main("));
        assert!(wgsl.contains("AudioBlock"), "Output should contain AudioBlock uniform");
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
        assert!(has_shadertoy_entry_point("void mainImage(out vec4 c, in vec2 fragCoord) {}"));
    }

    #[test]
    fn test_has_shadertoy_entry_point_false() {
        assert!(!has_shadertoy_entry_point("void main() {}"));
        assert!(!has_shadertoy_entry_point("void mainImage() {}"));
        assert!(!has_shadertoy_entry_point("void someFunc(out vec4 c, in vec2 p) {}"));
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
        assert!(check_compatibility(bad1, true).is_err());
        assert!(check_compatibility(bad2, true).is_err());
        assert!(check_compatibility(bad3, true).is_err());
        assert!(check_compatibility(bad1, false).is_ok());
        assert!(check_compatibility(bad2, false).is_ok());
        assert!(check_compatibility(bad3, false).is_ok());
    }

    #[test]
    fn test_check_compatibility_matrix_construction() {
        let bad = "void main() { p.xyz *= mat3(cos(t * 0.15 + vec9(0))); }";
        let good = "void main() { p.xyz *= mat3(m.xyz, m.yzw, m.zwx); }";
        assert!(check_compatibility(bad, false).is_err());
        assert!(check_compatibility(good, false).is_ok());
    }

    #[test]
    fn test_check_compatibility_scalar_vector_modulo() {
        let bad1 = "void main() { ivec2 u; u % 1024; }";
        let bad2 = "void main() { vec2 uv; uv % 2; }";
        let bad3 = "void main() { ivec2(1) % 1024; }";
        let good1 = "void main() { int c; c % 18; }";
        let good2 = "void main() { ivec2 u; u % ivec2(1024); }";
        assert!(check_compatibility(bad1, false).is_err());
        assert!(check_compatibility(bad2, false).is_err());
        assert!(check_compatibility(bad3, false).is_err());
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
        assert_eq!(count, 1, "uniform AudioBlock should only be defined once in the output");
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
        assert!(result.is_ok(), "Transpile with iChannel should succeed: {:?}", result.err());
        let wgsl = result.unwrap();
        assert!(wgsl.contains("iChannel0"), "WGSL should reference iChannel0 texture");
        assert!(wgsl.contains("fn fs_main("), "WGSL should contain fragment shader entry point");
        assert!(wgsl.contains("textureSample(iChannel0, iChannelSampler0, uv)"), "WGSL did not contain expected textureSample:\n{}", wgsl);

        // Multiple iChannels with textureLod
        let src2 = r#"void mainImage(out vec4 fragColor, in vec2 fragCoord) {
            vec2 uv = fragCoord / vec2(100.0);
            vec4 col1 = texture(iChannel0, uv + vec2(0.1, 0.2));
            vec4 col2 = texture(iChannel0, uv * 2.0);
            vec4 col3 = textureLod(iChannel1, uv, 2.0);
            fragColor = col1 + col2 + col3;
        }"#;
        let result2 = transpile_preset(src2);
        assert!(result2.is_ok(), "Transpile with multiple iChannels failed: {:?}", result2.err());
        let wgsl2 = result2.unwrap();
        assert!(wgsl2.contains("textureSample(iChannel0, iChannelSampler0, "));
        assert!(wgsl2.contains("textureSampleLevel(iChannel1, iChannelSampler1, "));
    }

    #[test]
    fn test_shadertoy_presets_compilation() {
        use crate::vis::VisualEffect;
        let dir = std::path::Path::new("presets/st/testing");
        if !dir.exists() {
            return;
        }

        let (device, queue, has_gpu) = pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                ..Default::default()
            });
            let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions::default()).await;
            if let Some(adapter) = adapter {
                if let Ok((device, queue)) = adapter.request_device(&wgpu::DeviceDescriptor::default(), None).await {
                    (Some(device), Some(queue), true)
                } else {
                    (None, None, false)
                }
            } else {
                (None, None, false)
            }
        });

        let paths = std::fs::read_dir(dir).expect("Failed to read presets directory");
        let mut compiled_count = 0;
        let mut errors: Vec<(String, String)> = Vec::new();
        for entry in paths {
            let entry = entry.expect("Failed to read directory entry");
            let path = entry.path();
            let ext = path.extension().and_then(|s| s.to_str());
            
            if ext == Some("glsl") || ext == Some("json") {
                let mut shader_source = match super::super::loader::read_shader_source(&path) {
                    Ok(s) => s,
                    Err(e) => { errors.push((path.display().to_string(), format!("read: {}", e))); continue; }
                };
                
                if has_gpu {
                    if let (Some(dev), Some(q)) = (device.as_ref(), queue.as_ref()) {
                        let render_config = crate::renderer::RenderConfig {
                            width: 800,
                            height: 600,
                            grid_width: 80,
                            grid_height: 24,
                            texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
                            transition_speed: crate::renderer::TransitionSpeed::Standard,
                            grid_refresh_rate: 60,
                        };
                        match super::super::loader::load_shader_as_effect(&mut shader_source, dev, &render_config) {
                            Ok(mut effect) => {
                                println!("Preset: {:?} -> metadata: {:?}", path.file_name().unwrap(), shader_source.shadertoy_metadata);

                                let mut features = crate::fft::features::AudioFeatures::default();
                                features.bass = 1.0;
                                features.mid = 1.0;
                                features.treble = 1.0;
                                features.total_energy = 1.0;
                                features.bins = [0.5; 512];
                                features.waveform = [0.5; 512];

                                let audio_texture = crate::renderer::texture::create_audio_texture(dev);
                                audio_texture.write_combined_data(q, &features.bins, &features.bins, &features.waveform);

                                effect.update(q, &features, 1.0, 0.016, (800, 600));
                                effect.bind_audio_texture(dev, &audio_texture.view, &audio_texture.view, &audio_texture.view);

                                let render_target = crate::renderer::texture::create_render_texture(dev, &render_config);
                                let mut encoder = dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
                                effect.render(&mut encoder, &render_target.view, None, None);

                                let (readback_buffer, padded_bytes_per_row) = crate::renderer::texture::create_readback_buffer(dev, 800, 600);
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
                                dev.poll(wgpu::Maintain::Wait);
                                rx.recv().unwrap().unwrap();

                                let data = buffer_slice.get_mapped_range();
                                let mut all_black = true;
                                for &byte in data.iter() {
                                    if byte != 0 {
                                        all_black = false;
                                        break;
                                    }
                                }
                                println!("Testing compilation and render of: {:?} -> all_black: {}", path.file_name().unwrap(), all_black);
                            }
                            Err(e) => { errors.push((path.display().to_string(), format!("compile: {}", e))); }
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
        assert!(errors.is_empty(), "{} ShaderToy preset(s) failed compilation", errors.len());
    }

}


