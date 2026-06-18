use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

use super::transpile::normalize_version;
use super::transpile::{
    WGSL_ICANAL_PREAMBLE, ensure_all_paths_return, extract_and_move_global_initializers,
    glsl_to_wgsl, postprocess_wgsl, preprocess_for_naga,
};

/// ISF input parameter (uniform)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsfParam {
    #[serde(alias = "NAME")]
    pub name: String,
    #[serde(rename = "type", alias = "TYPE")]
    pub type_: String,
    #[serde(alias = "MIN")]
    pub min: Option<serde_json::Value>,
    #[serde(alias = "MAX")]
    pub max: Option<serde_json::Value>,
    #[serde(alias = "DEFAULT")]
    pub default: Option<serde_json::Value>,
}

/// ISF metadata field
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsfField {
    #[serde(alias = "NAME")]
    pub name: String,
    #[serde(rename = "type", alias = "TYPE")]
    pub type_: String,
}

/// ISF pass description
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsfPass {
    #[serde(alias = "TARGET")]
    pub target: Option<String>,
    #[serde(alias = "PERSISTENT", default)]
    pub persistent: bool,
    #[serde(skip)]
    pub wgsl: Option<String>,
}

/// Top-level ISF metadata extracted from SHADERDATA block or standard ISF comment block
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsfMetadata {
    #[serde(alias = "INPUTS", default)]
    pub inputs: Vec<IsfParam>,
    #[serde(alias = "FIELDS", default)]
    pub fields: Vec<IsfField>,
    #[serde(alias = "PASSES", default)]
    pub passes: Vec<IsfPass>,
}

// ── Static regexes (compiled once per process lifetime) ──

static RE_SHADERDATA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"/\*\*\s*SHADERDATA\s*\n?(.*?)\n?\s*\*/")
        .expect("RE_SHADERDATA: valid SHADERDATA comment pattern")
});

static RE_ISF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)/\*[\s\n]*(\{.*?\})[\s\n]*\*/").expect("RE_ISF: valid ISF JSON block pattern")
});

static RE_UNIFORM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*uniform\s+(\w+)\s+(\w+)\s*;\s*")
        .expect("RE_UNIFORM: valid uniform declaration pattern")
});

static RE_INPUTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(varying|in)\s+[^;\n]+;\s*\n?")
        .expect("RE_INPUTS: valid varying/in declaration pattern")
});

static RE_MAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)\bvoid\s+main\s*\(\s*[^)]*\)\s*\{")
        .expect("RE_MAIN: valid void main function pattern")
});

static RE_SWIZZLE_OP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\w+\.(?:xy|xz|yz|xyz|rgb|xyzw))\s*(\*=|\+=|-=|/=)\s*([^;]+)")
        .expect("RE_SWIZZLE_OP: valid swizzle operator assignment pattern")
});

/// Extract the SHADERDATA block or standard ISF metadata block from GLSL shader source.
///
/// Returns the JSON content (trimmed) or None if no block is found.
pub fn extract_isf_block(source: &str) -> Option<String> {
    // Try SHADERDATA format first (backwards compatibility)
    if let Some(caps) = RE_SHADERDATA.captures(source) {
        return Some(caps[1].trim().to_string());
    }

    // Try standard ISF format: /*{ ... }*/ or /* { ... } */
    // Using inline flag (?s) for dot_matches_new_line
    if let Some(caps) = RE_ISF.captures(source) {
        return Some(caps[1].trim().to_string());
    }

    None
}

/// Deserialize ISF JSON string into IsfMetadata.
pub fn deserialize_isf(json_str: &str) -> Result<IsfMetadata, serde_json::Error> {
    serde_json::from_str(json_str)
}

/// Generate a GLSL uniform block from ISF parameters.
///
/// Type mapping:
/// - "float" → "float"
/// - "integer"/"long" → "int"
/// - "color" → "vec4" (Std140 aligned vec4 for RGBA)
/// - "point2D" → "vec2"
/// - "bool" → "bool"
pub fn generate_uniform_struct(params: &[IsfParam]) -> String {
    let mut fields = String::new();

    for param in params {
        let safe_name = param.name.replace(' ', "_");
        match param.type_.as_str() {
            "float" => fields.push_str(&format!("    float {};\n", safe_name)),
            "integer" | "long" => fields.push_str(&format!("    int {};\n", safe_name)),
            "color" => fields.push_str(&format!("    vec4 {};\n", safe_name)),
            "point2D" => fields.push_str(&format!("    vec2 {};\n", safe_name)),
            "bool" => fields.push_str(&format!("    int _isf_bool_{};\n", safe_name)),
            "image" | "audio" | "audioFFT" | "texture" => {
                // Skip texture/image params — handled as samplers separately
                continue;
            }
            _ => {
                // Unknown type — treat as float
                fields.push_str(&format!("    float {};\n", param.name));
            }
        }
    }

    if fields.is_empty() {
        String::new()
    } else {
        format!(
            "layout(binding = 2) uniform IsfUniformBlock {{\n{}}};",
            fields
        )
    }
}

const ISF_PREAMBLE_VARS: &str = r#"// ISF preamble variables and helper macros
float dot(float x, float y) { return x * y; }
#define gl_FragCoord vec4(gl_FragCoord.x * (_isf_audio_block._isf_resolution.y > 0.0 ? 1080.0 / _isf_audio_block._isf_resolution.y : 1.0), 1080.0 - gl_FragCoord.y * (_isf_audio_block._isf_resolution.y > 0.0 ? 1080.0 / _isf_audio_block._isf_resolution.y : 1.0), gl_FragCoord.z, gl_FragCoord.w)
vec2 RENDERSIZE;
#define TIME _isf_audio_block._isf_time
#define TIMEDELTA _isf_audio_block._isf_delta_time
#define FRAMEINDEX int(_isf_audio_block._isf_time * 60.0)
vec4 DATE;
#define isf_FragNormCoord (gl_FragCoord.xy / RENDERSIZE)
#define vv_FragNormCoord isf_FragNormCoord
#define gl_FragColor fragColor

#define u_bass _isf_audio_block._isf_bass
#define u_mid _isf_audio_block._isf_mid
#define u_treble _isf_audio_block._isf_treble
#define u_energy _isf_audio_block._isf_total_energy
#define u_spectral_flux _isf_audio_block._isf_spectral_flux
#define u_beat _isf_audio_block._isf_beat

// ISF pixel fetching functions
#define IMG_THIS_PIXEL(img) texture(img, gl_FragCoord.xy / RENDERSIZE)
#define IMG_NORM_PIXEL(img, uv) texture(img, uv)
#define IMG_PIXEL(img, uv) texture(img, uv / RENDERSIZE)

// Custom varying/in offsets mapping
#define left_coord (isf_FragNormCoord + vec2(-1.0 / RENDERSIZE.x, 0.0))
#define right_coord (isf_FragNormCoord + vec2(1.0 / RENDERSIZE.x, 0.0))
#define above_coord (isf_FragNormCoord + vec2(0.0, 1.0 / RENDERSIZE.y))
#define below_coord (isf_FragNormCoord + vec2(0.0, -1.0 / RENDERSIZE.y))
#define lefta_coord (isf_FragNormCoord + vec2(-2.0 / RENDERSIZE.x, 0.0))
#define righta_coord (isf_FragNormCoord + vec2(2.0 / RENDERSIZE.x, 0.0))
#define leftb_coord (isf_FragNormCoord + vec2(-3.0 / RENDERSIZE.x, 0.0))
#define rightb_coord (isf_FragNormCoord + vec2(3.0 / RENDERSIZE.x, 0.0))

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

fn expand_isf_macros(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut result = String::new();
    let mut idx = 0;
    while idx < chars.len() {
        let matched = if idx + 14 <= chars.len()
            && chars[idx..idx + 14].iter().collect::<String>() == "IMG_THIS_PIXEL"
        {
            Some((14, "this"))
        } else if idx + 14 <= chars.len()
            && chars[idx..idx + 14].iter().collect::<String>() == "IMG_NORM_PIXEL"
        {
            Some((14, "norm"))
        } else if idx + 9 <= chars.len()
            && chars[idx..idx + 9].iter().collect::<String>() == "IMG_PIXEL"
        {
            Some((9, "pixel"))
        } else {
            None
        };

        if let Some((keyword_len, kind)) = matched {
            let mut search_idx = idx + keyword_len;
            while search_idx < chars.len() && chars[search_idx].is_whitespace() {
                search_idx += 1;
            }
            if search_idx < chars.len() && chars[search_idx] == '(' {
                // Find matching closing parenthesis
                let start_args = search_idx + 1;
                let mut end_args = start_args;
                let mut paren_count = 1;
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
                    match kind {
                        "this" => {
                            let img = args_str.trim();
                            result.push_str(&format!(
                                "texture({}, gl_FragCoord.xy / RENDERSIZE)",
                                img
                            ));
                        }
                        "norm" => {
                            if let Some(comma_pos) = args_str.find(',') {
                                let img = args_str[..comma_pos].trim();
                                let uv = args_str[comma_pos + 1..].trim();
                                result.push_str(&format!("texture({}, {})", img, uv));
                            } else {
                                result
                                    .push_str(&format!("texture({}, vec2(0.5))", args_str.trim()));
                            }
                        }
                        "pixel" => {
                            if let Some(comma_pos) = args_str.find(',') {
                                let img = args_str[..comma_pos].trim();
                                let uv = args_str[comma_pos + 1..].trim();
                                result.push_str(&format!("texture({}, {} / RENDERSIZE)", img, uv));
                            } else {
                                result
                                    .push_str(&format!("texture({}, vec2(0.5))", args_str.trim()));
                            }
                        }
                        _ => {}
                    }
                    idx = end_args + 1;
                    continue;
                }
            }
        }

        result.push(chars[idx]);
        idx += 1;
    }
    result
}

pub fn transpile_isf(source: &str, metadata: &IsfMetadata) -> Result<String, String> {
    let default_pass_idx = if metadata.passes.is_empty() {
        0
    } else {
        metadata.passes.len().saturating_sub(1)
    };
    transpile_isf_pass(source, metadata, default_pass_idx)
}

/// Rewrite swizzle operator assignments to explicit assignments.
/// e.g., `p.xz *= rot` → `p.xz = p.xz * rot`
fn rewrite_swizzle_operators(source: &str) -> String {
    RE_SWIZZLE_OP
        .replace_all(source, |caps: &regex::Captures| {
            let target = &caps[1];
            let op = &caps[2];
            let expr = &caps[3].trim();
            let binary_op = match op {
                "*=" => "*",
                "+=" => "+",
                "-=" => "-",
                "/=" => "/",
                _ => unreachable!(),
            };
            format!("{} = {} {} ({})", target, target, binary_op, expr)
        })
        .to_string()
}

pub fn transpile_isf_pass(
    source: &str,
    metadata: &IsfMetadata,
    pass_index: usize,
) -> Result<String, String> {
    // 1. Normalize version directive
    let normalized = normalize_version(source);

    // Expand ISF macros (IMG_THIS_PIXEL, IMG_NORM_PIXEL, IMG_PIXEL) to standard texture calls
    let expanded = expand_isf_macros(&normalized);

    // Rewrite swizzle operator assignments (e.g., p.xz *= rot → p.xz = p.xz * rot)
    let expanded = rewrite_swizzle_operators(&expanded);

    // Rename 'smooth' function to avoid GLSL reserved keyword conflict
    // 'smooth' is an interpolation qualifier that Naga treats as a keyword
    let expanded = expanded
        .replace("smooth(", "smoothFunc(")
        .replace("smooth (", "smoothFunc (");

    // 2. Map ISF image/texture/buffer inputs to iChannel variables in the source text
    let has_audio_input = metadata
        .inputs
        .iter()
        .any(|p| p.type_ == "audio" || p.type_ == "audioFFT");
    let mut next_channel = if has_audio_input { 2 } else { 1 };
    let mut mapped_first_image = false;
    let mut replacements = Vec::new();

    for param in &metadata.inputs {
        match param.type_.as_str() {
            "image" | "audio" | "audioFFT" | "texture" => {
                let channel_num = if param.type_ == "audio" {
                    0
                } else if param.type_ == "audioFFT" {
                    1
                } else {
                    if !has_audio_input && !mapped_first_image {
                        mapped_first_image = true;
                        0
                    } else {
                        let ch = next_channel.min(9);
                        next_channel += 1;
                        ch
                    }
                };
                replacements.push((param.name.clone(), format!("iChannel{}", channel_num)));
            }
            _ => {}
        }
    }

    for pass in &metadata.passes {
        if let Some(ref target) = pass.target {
            let ch = next_channel.min(9);
            next_channel += 1;
            replacements.push((target.clone(), format!("iChannel{}", ch)));
        }
    }

    // 3. Strip ISF metadata block from source (so Naga preprocessor doesn't get confused)
    let mut clean_source = expanded;
    clean_source = RE_ISF.replace(&clean_source, "").to_string();
    clean_source = RE_SHADERDATA.replace(&clean_source, "").to_string();

    // Apply the replacements with word boundaries to map variables to iChannel variables
    for (old_name, new_name) in replacements {
        let re = Regex::new(&format!(r"\b{}\b", old_name)).unwrap();
        clean_source = re.replace_all(&clean_source, &new_name).to_string();
    }

    // Sanitize ISF input names that contain spaces (e.g., "Ring amount" -> "Ring_amount")
    for param in &metadata.inputs {
        if param.name.contains(' ') {
            let safe_name = param.name.replace(' ', "_");
            let re = Regex::new(&format!(r"\b{}\b", regex::escape(&param.name))).unwrap();
            clean_source = re.replace_all(&clean_source, &safe_name).to_string();
        }
    }

    // Strip standalone uniforms that don't have layout bindings
    // and replace them with standard global variable declarations.
    // This allows them to compile with Naga.
    clean_source = RE_UNIFORM
        .replace_all(&clean_source, |caps: &regex::Captures| {
            let type_ = &caps[1];
            let name = &caps[2];
            let default_val = match type_ {
                "float" | "double" => "0.0",
                "int" | "uint" => "0",
                "bool" => "false",
                "vec2" => "vec2(0.0)",
                "vec3" => "vec3(0.0)",
                "vec4" => "vec4(0.0)",
                "ivec2" => "ivec2(0)",
                "ivec3" => "ivec3(0)",
                "ivec4" => "ivec4(0)",
                _ => "0.0",
            };
            format!("{} {} = {};\n", type_, name, default_val)
        })
        .to_string();

    // 4. Strip input variable declarations (varying / in)
    clean_source = RE_INPUTS.replace_all(&clean_source, "").to_string();

    // Extract and move non-constant global initializers to main()
    // (Naga 29 accepts constant initializers at global scope but rejects runtime ones)
    let (mut clean_source, assignments) = extract_and_move_global_initializers(&clean_source);

    // Map boolean variables inside IsfUniformBlock (which are int in WebGPU) to global defines
    let mut bool_defines = String::new();
    for param in &metadata.inputs {
        if param.type_ == "bool" {
            let safe_name = param.name.replace(' ', "_");
            bool_defines.push_str(&format!(
                "#define {} (_isf_bool_{} != 0)\n",
                safe_name, safe_name
            ));
        }
    }

    let mut initial_assignments = String::new();
    initial_assignments.push_str("    RENDERSIZE = _isf_audio_block._isf_resolution.y > 0.0 ? _isf_audio_block._isf_resolution * (1080.0 / _isf_audio_block._isf_resolution.y) : _isf_audio_block._isf_resolution;\n");
    initial_assignments.push_str("    DATE = vec4(_isf_audio_block._isf_iDate_x, _isf_audio_block._isf_iDate_y, _isf_audio_block._isf_iDate_z, _isf_audio_block._isf_iDate_w);\n");

    let replacement = format!("void main() {{\n{}{}", initial_assignments, assignments);
    clean_source = RE_MAIN.replace(&clean_source, &replacement).to_string();

    // Ensure all control paths in non-void functions return a value
    clean_source = ensure_all_paths_return(&clean_source);

    // Let's inject uniforms struct generated from input metadata
    let struct_str = generate_uniform_struct(&metadata.inputs);

    // 5. Inject ISF preamble with IsfUniformBlock placed BEFORE macros to prevent name collisions
    let full_source = format!(
        "#version 440 core\n\
        layout(location = 0) out vec4 fragColor;\n\n\
        {}\n\n\
        layout(binding = 0) uniform AudioBlock {{\n\
            float _isf_bass;\n\
            float _isf_mid;\n\
            float _isf_treble;\n\
            float _isf_total_energy;\n\
            float _isf_spectral_flux;\n\
            int _isf_beat;\n\
            float _isf_time;\n\
            float _isf_delta_time;\n\
            vec2 _isf_resolution;\n\
            float _isf_iAudioLevel_x;\n\
            float _isf_iAudioLevel_y;\n\
            float _isf_iAudio_total;\n\
            float _isf_iDate_x;\n\
            float _isf_iDate_y;\n\
            float _isf_iDate_z;\n\
            float _isf_iDate_w;\n\
            vec4 _isf_iChannelResolution[10];\n\
            vec4 _isf_iMouse;\n\
            int _isf_iMouseButton;\n\
            float _isf_iSampleRate;\n\
            vec2 _pad;\n\
            vec4 _isf_rand_frame;\n\
        }} _isf_audio_block;\n\n\
        #define PASSINDEX {}\n\
        {}\n\
        {}\n\n\
        {}",
        struct_str, pass_index, ISF_PREAMBLE_VARS, bool_defines, clean_source
    );

    // 6. Preprocess for Naga (strips sampler2D, replaces texture() calls on iChannel variables)
    let preprocessed = preprocess_for_naga(&full_source);

    // 7. Transpile via Naga
    let wgsl = match glsl_to_wgsl(&preprocessed) {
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

    // Prepend iChannel bindings
    Ok(format!("{}\n{}", WGSL_ICANAL_PREAMBLE, wgsl))
}

/// Extracts SHADERDATA block, deserializes ISF metadata, generates GLSL struct,
/// and prepends it to the source. Returns original source unchanged if no
/// SHADERDATA block is found or if deserialization fails.
pub fn inject_isf_uniforms(glsl_source: &str) -> String {
    match extract_isf_block(glsl_source) {
        None => glsl_source.to_string(),
        Some(json_str) => match deserialize_isf(&json_str) {
            Err(_) => glsl_source.to_string(),
            Ok(metadata) => {
                let struct_str = generate_uniform_struct(&metadata.inputs);
                format!("{}\n\n{}", struct_str, glsl_source)
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vis::effect_trait::VisualEffect;

    #[test]
    fn test_extract_isf_block_found() {
        let source = r#"#version 440 core
/** SHADERDATA { "inputs": [{"name": "test", "type": "float"}] } */
void main() {}
"#;
        let result = extract_isf_block(source);
        assert!(result.is_some());
        let json = result.unwrap();
        assert!(json.contains("inputs"));
        assert!(json.contains("test"));
    }

    #[test]
    fn test_extract_isf_block_missing() {
        let source = "#version 440 core\nvoid main() {}";
        let result = extract_isf_block(source);
        assert!(result.is_none());
    }

    #[test]
    fn test_deserialize_valid_json() {
        let json = r#"{
            "inputs": [
                {"name": "param1", "type": "float", "default": 0.5},
                {"name": "param2", "type": "integer", "min": 0, "max": 10}
            ],
            "fields": [
                {"name": "width", "type": "int"}
            ]
        }"#;
        let result = deserialize_isf(json);
        assert!(result.is_ok());
        let metadata = result.unwrap();
        assert_eq!(metadata.inputs.len(), 2);
        assert_eq!(metadata.inputs[0].name, "param1");
        assert_eq!(metadata.inputs[0].type_, "float");
        assert_eq!(
            metadata.inputs[0].default,
            Some(serde_json::Value::from(0.5f64))
        );
        assert_eq!(metadata.inputs[1].name, "param2");
        assert_eq!(metadata.inputs[1].type_, "integer");
        assert_eq!(metadata.inputs[1].min, Some(serde_json::Value::from(0)));
        assert_eq!(metadata.inputs[1].max, Some(serde_json::Value::from(10)));
        assert_eq!(metadata.fields.len(), 1);
        assert_eq!(metadata.fields[0].name, "width");
    }

    #[test]
    fn test_deserialize_uppercase_json() {
        let json = r#"{
            "INPUTS": [
                {"NAME": "param1", "TYPE": "color", "DEFAULT": [1.0, 0.0, 0.0, 1.0]}
            ]
        }"#;
        let result = deserialize_isf(json);
        assert!(result.is_ok());
        let metadata = result.unwrap();
        assert_eq!(metadata.inputs.len(), 1);
        assert_eq!(metadata.inputs[0].name, "param1");
        assert_eq!(metadata.inputs[0].type_, "color");
        assert!(metadata.inputs[0].default.is_some());
    }

    #[test]
    fn test_extract_isf_block_standard_comment() {
        let source = r#"/*
{
  "INPUTS": []
}
*/
void main() {}"#;
        let result = extract_isf_block(source);
        assert!(result.is_some());
        let json = result.unwrap();
        assert!(json.contains("INPUTS"));
    }

    #[test]
    fn test_deserialize_invalid_json() {
        let json = "{ invalid json }";
        let result = deserialize_isf(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_generate_uniform_struct_float() {
        let params = vec![IsfParam {
            name: "paramName".to_string(),
            type_: "float".to_string(),
            min: None,
            max: None,
            default: None,
        }];
        let result = generate_uniform_struct(&params);
        assert!(result.contains("float paramName;"));
        assert!(result.contains("uniform IsfUniformBlock"));
    }

    #[test]
    fn test_generate_uniform_struct_mixed() {
        let params = vec![
            IsfParam {
                name: "floatParam".to_string(),
                type_: "float".to_string(),
                min: None,
                max: None,
                default: None,
            },
            IsfParam {
                name: "intParam".to_string(),
                type_: "integer".to_string(),
                min: None,
                max: None,
                default: None,
            },
            IsfParam {
                name: "colorParam".to_string(),
                type_: "color".to_string(),
                min: None,
                max: None,
                default: None,
            },
            IsfParam {
                name: "texParam".to_string(),
                type_: "texture".to_string(),
                min: None,
                max: None,
                default: None,
            },
            IsfParam {
                name: "boolParam".to_string(),
                type_: "bool".to_string(),
                min: None,
                max: None,
                default: None,
            },
        ];
        let result = generate_uniform_struct(&params);
        assert!(result.contains("float floatParam;"));
        assert!(result.contains("int intParam;"));
        assert!(result.contains("vec4 colorParam;"));
        assert!(result.contains("int _isf_bool_boolParam;"));
        assert!(
            !result.contains("texParam"),
            "texture type should be skipped"
        );
    }

    #[test]
    fn test_isf_presets_compilation() {
        let dir = std::path::Path::new("presets/debugging/isf");
        if !dir.exists() {
            return;
        }

        // Initialize wgpu device for verification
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

        let (render_target, intermediate_target, audio_texture, feedback_target) =
            if let (true, Some(dev)) = (has_gpu, device.as_ref()) {
                (
                    Some(crate::renderer::texture::create_render_texture(
                        dev,
                        &render_config,
                    )),
                    Some(crate::renderer::texture::create_render_texture(
                        dev,
                        &render_config,
                    )),
                    Some(crate::renderer::texture::create_audio_texture(dev)),
                    Some(crate::renderer::texture::create_render_texture(
                        dev,
                        &render_config,
                    )),
                )
            } else {
                (None, None, None, None)
            };

        let paths = std::fs::read_dir(dir).expect("Failed to read presets directory");
        let mut compiled_count = 0;
        let mut errors: Vec<(String, String)> = Vec::new();
        for entry in paths {
            let entry = entry.expect("Failed to read directory entry");
            let path = entry.path();
            let ext = path.extension().and_then(|s| s.to_str());
            if ext == Some("fs") || ext == Some("zip") {
                println!("TEST PROCESSING ISF FILE: {:?}", path);
                let content = match ext {
                    Some("zip") => match crate::shaders::zip_loader::read_zip_entry(&path, ".fs") {
                        Ok((_name, c)) => c,
                        Err(e) => {
                            errors.push((path.display().to_string(), format!("zip read: {}", e)));
                            continue;
                        }
                    },
                    _ => match std::fs::read_to_string(&path) {
                        Ok(c) => c,
                        Err(e) => {
                            errors
                                .push((path.display().to_string(), format!("read: {}", e)));
                            continue;
                        }
                    },
                };
                let metadata_str = match extract_isf_block(&content) {
                    Some(m) => m,
                    None => {
                        errors.push((path.display().to_string(), "no ISF block found".into()));
                        continue;
                    }
                };
                let metadata = deserialize_isf(&metadata_str).unwrap();
                let pass_count = metadata.passes.len();
                let mut cpu_failed = false;
                if pass_count > 0 {
                    for i in 0..pass_count {
                        if let Err(e) = transpile_isf_pass(&content, &metadata, i) {
                            errors.push((
                                path.display().to_string(),
                                format!("CPU transpile pass {}: {}", i, e),
                            ));
                            cpu_failed = true;
                        }
                    }
                } else {
                    if let Err(e) = transpile_isf(&content, &metadata) {
                        errors.push((path.display().to_string(), format!("CPU transpile: {}", e)));
                        cpu_failed = true;
                    }
                }

                if cpu_failed {
                    continue;
                }

                if let Err(e) = crate::shaders::transpile::check_compatibility(&content, true) {
                    errors.push((
                        path.display().to_string(),
                        format!("compat: {}", e.human_readable()),
                    ));
                    continue;
                }

                if let (true, Some(dev), Some(q)) = (has_gpu, device.as_ref(), queue.as_ref()) {
                    let mut shader_source = match crate::shaders::loader::read_shader_source(&path)
                    {
                        Ok(s) => s,
                        Err(e) => {
                            errors.push((
                                path.display().to_string(),
                                format!("shader_source: {}", e),
                            ));
                            continue;
                        }
                    };
                    match crate::shaders::loader::load_shader_as_effect(
                        &mut shader_source,
                        dev,
                        &render_config,
                    ) {
                        Ok(mut effect) => {
                            let features = crate::fft::features::AudioFeatures {
                                bins: [0.5; 512],
                                waveform: [0.5; 512],
                                ..Default::default()
                            };

                            effect.update(q, &features, 1.0, 0.016, (800, 600));

                            let mut encoder =
                                dev.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                    label: None,
                                });

                            if let (Some(rt), Some(it), Some(at), Some(ft)) = (
                                render_target.as_ref(),
                                intermediate_target.as_ref(),
                                audio_texture.as_ref(),
                                feedback_target.as_ref(),
                            ) {
                                effect.bind_textures(
                                    dev, &at.view, &at.view, &at.view, &ft.view, &it.view,
                                );
                                effect.render(
                                    &mut encoder,
                                    &rt.view,
                                    Some(&it.view),
                                    Some(&ft.view),
                                );
                            }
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
            eprintln!("ISF preset FAIL: {} -> {}", name, reason);
        }
        assert!(
            errors.is_empty(),
            "{} ISF preset(s) failed compilation",
            errors.len()
        );
    }

    #[test]
    fn test_isf_multi_pass_transpilation() {
        let isf_src = r#"/*
{
  "INPUTS": [
    {
      "NAME": "inputImage",
      "TYPE": "image"
    }
  ],
  "PASSES": [
    {
      "TARGET": "bufferA",
      "PERSISTENT": true
    },
    {
      "TARGET": "bufferB"
    }
  ]
}
*/
void main() {
    vec4 col = IMG_THIS_PIXEL(inputImage);
    gl_FragColor = col;
}
"#;
        let metadata_str = extract_isf_block(isf_src).unwrap();
        let metadata = deserialize_isf(&metadata_str).unwrap();
        assert_eq!(metadata.passes.len(), 2);
        assert_eq!(metadata.passes[0].target.as_deref(), Some("bufferA"));
        assert_eq!(metadata.passes[1].target.as_deref(), Some("bufferB"));

        let wgsl_pass0 = transpile_isf_pass(isf_src, &metadata, 0).unwrap();
        assert!(wgsl_pass0.contains("fn fs_main("));

        let wgsl_pass1 = transpile_isf_pass(isf_src, &metadata, 1).unwrap();
        assert!(wgsl_pass1.contains("fn fs_main("));
    }

    #[test]
    fn test_print_preprocessed() {
        let dir = std::path::Path::new("presets/debugging/tests/isf-print-preprocessed");
        if !dir.exists() {
            return;
        }

        let mut test_files: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    let ext = path.extension().and_then(|s| s.to_str());
                    if ext == Some("zip") || ext == Some("fs") {
                        test_files.push(path);
                    }
                }
            }
        }
        if test_files.is_empty() {
            return;
        }

        for path in &test_files {
            let source = if path.extension().and_then(|s| s.to_str()) == Some("zip") {
                match crate::shaders::zip_loader::read_zip_entry(path, ".fs") {
                    Ok((_name, content)) => content,
                    Err(e) => {
                        eprintln!("SKIP {:?}: {}", path, e);
                        continue;
                    }
                }
            } else {
                match std::fs::read_to_string(path) {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("SKIP {:?}: {}", path, e);
                        continue;
                    }
                }
            };

            let metadata_str = match extract_isf_block(&source) {
                Some(m) => m,
                None => {
                    eprintln!("SKIP {:?}: no ISF block found", path);
                    continue;
                }
            };
            let metadata = match deserialize_isf(&metadata_str) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("SKIP {:?}: {}", path, e);
                    continue;
                }
            };

            // 1. Normalize version directive
            let normalized = normalize_version(&source);

            // Expand ISF macros (IMG_THIS_PIXEL, IMG_NORM_PIXEL, IMG_PIXEL) to standard texture calls
            let expanded = expand_isf_macros(&normalized);

            // Rewrite swizzle operator assignments (e.g., p.xz *= rot → p.xz = p.xz * rot)
            let expanded = rewrite_swizzle_operators(&expanded);

            // Rename 'smooth' function to avoid GLSL reserved keyword conflict
            let expanded = expanded
                .replace("smooth(", "smoothFunc(")
                .replace("smooth (", "smoothFunc (");

            // 2. Map ISF image/texture/buffer inputs to iChannel variables in the source text
            let has_audio_input = metadata
                .inputs
                .iter()
                .any(|p| p.type_ == "audio" || p.type_ == "audioFFT");
            let mut next_channel = if has_audio_input { 2 } else { 1 };
            let mut mapped_first_image = false;
            let mut replacements = Vec::new();

            for param in &metadata.inputs {
                match param.type_.as_str() {
                    "image" | "audio" | "audioFFT" | "texture" => {
                        let channel_num = if param.type_ == "audio" {
                            0
                        } else if param.type_ == "audioFFT" {
                            1
                        } else {
                            if !has_audio_input && !mapped_first_image {
                                mapped_first_image = true;
                                0
                            } else {
                                let ch = next_channel.min(9);
                                next_channel += 1;
                                ch
                            }
                        };
                        replacements
                            .push((param.name.clone(), format!("iChannel{}", channel_num)));
                    }
                    _ => {}
                }
            }

            for pass in &metadata.passes {
                if let Some(ref target) = pass.target {
                    let ch = next_channel.min(9);
                    next_channel += 1;
                    replacements.push((target.clone(), format!("iChannel{}", ch)));
                }
            }

            // 3. Strip ISF metadata block from source (so Naga preprocessor doesn't get confused)
            let mut clean_source = expanded;
            clean_source = RE_ISF.replace(&clean_source, "").to_string();
            clean_source = RE_SHADERDATA.replace(&clean_source, "").to_string();

            // Apply the replacements with word boundaries to map variables to iChannel variables
            for (old_name, new_name) in replacements {
                let re = Regex::new(&format!(r"\b{}\b", old_name)).unwrap();
                clean_source = re.replace_all(&clean_source, &new_name).to_string();
            }

            // Sanitize ISF input names that contain spaces (e.g., "Ring amount" -> "Ring_amount")
            for param in &metadata.inputs {
                if param.name.contains(' ') {
                    let safe_name = param.name.replace(' ', "_");
                    let re =
                        Regex::new(&format!(r"\b{}\b", regex::escape(&param.name))).unwrap();
                    clean_source = re.replace_all(&clean_source, &safe_name).to_string();
                }
            }

            // Strip standalone uniforms that don't have layout bindings
            clean_source = RE_UNIFORM
                .replace_all(&clean_source, |caps: &regex::Captures| {
                    let type_ = &caps[1];
                    let name = &caps[2];
                    let default_val = match type_ {
                        "float" | "double" => "0.0",
                        "int" | "uint" => "0",
                        "bool" => "false",
                        "vec2" => "vec2(0.0)",
                        "vec3" => "vec3(0.0)",
                        "vec4" => "vec4(0.0)",
                        "ivec2" => "ivec2(0)",
                        "ivec3" => "ivec3(0)",
                        "ivec4" => "ivec4(0)",
                        _ => "0.0",
                    };
                    format!("{} {} = {};\n", type_, name, default_val)
                })
                .to_string();

            // 4. Strip input variable declarations (varying / in)
            clean_source = RE_INPUTS.replace_all(&clean_source, "").to_string();

            // Extract and move non-constant global initializers to main()
            let (mut clean_source, assignments) =
                extract_and_move_global_initializers(&clean_source);

            // Map boolean variables inside IsfUniformBlock (which are int in WebGPU) to global defines
            let mut bool_defines = String::new();
            for param in &metadata.inputs {
                if param.type_ == "bool" {
                    let safe_name = param.name.replace(' ', "_");
                    bool_defines.push_str(&format!(
                        "#define {} (_isf_bool_{} != 0)\n",
                        safe_name, safe_name
                    ));
                }
            }

            let mut initial_assignments = String::new();
            initial_assignments.push_str("    RENDERSIZE = _isf_audio_block._isf_resolution.y > 0.0 ? _isf_audio_block._isf_resolution * (1080.0 / _isf_audio_block._isf_resolution.y) : _isf_audio_block._isf_resolution;\n");
            initial_assignments.push_str("    DATE = vec4(_isf_audio_block._isf_iDate_x, _isf_audio_block._isf_iDate_y, _isf_audio_block._isf_iDate_z, _isf_audio_block._isf_iDate_w);\n");

            let replacement = format!("void main() {{\n{}{}", initial_assignments, assignments);
            clean_source = RE_MAIN.replace(&clean_source, &replacement).to_string();

            // Ensure all control paths in non-void functions return a value
            clean_source = ensure_all_paths_return(&clean_source);

            // Let's inject uniforms struct generated from input metadata
            let struct_str = generate_uniform_struct(&metadata.inputs);

            // 5. Inject ISF preamble with IsfUniformBlock placed BEFORE macros to prevent name collisions
            let full_source = format!(
                "#version 440 core\n\
                layout(location = 0) out vec4 fragColor;\n\n\
                {}\n\n\
                layout(binding = 0) uniform AudioBlock {{\n\
                    float _isf_bass;\n\
                    float _isf_mid;\n\
                    float _isf_treble;\n\
                    float _isf_total_energy;\n\
                    float _isf_spectral_flux;\n\
                    int _isf_beat;\n\
                    float _isf_time;\n\
                    float _isf_delta_time;\n\
                    vec2 _isf_resolution;\n\
                    float _isf_iAudioLevel_x;\n\
                    float _isf_iAudioLevel_y;\n\
                    float _isf_iAudio_total;\n\
                    float _isf_iDate_x;\n\
                    float _isf_iDate_y;\n\
                    float _isf_iDate_z;\n\
                    float _isf_iDate_w;\n\
                    vec4 _isf_iChannelResolution[10];\n\
                    vec4 _isf_iMouse;\n\
                    int _isf_iMouseButton;\n\
                    float _isf_iSampleRate;\n\
                    vec2 _pad;\n\
                    vec4 _isf_rand_frame;\n\
                }} _isf_audio_block;\n\n\
                #define PASSINDEX 0\n\
                {}\n\
                {}\n\n\
                {}",
                struct_str, ISF_PREAMBLE_VARS, bool_defines, clean_source
            );

            // 6. Preprocess for Naga (strips sampler2D, replaces texture() calls on iChannel variables)
            let preprocessed = preprocess_for_naga(&full_source);

            std::fs::write("test_preprocessed.glsl", &preprocessed).unwrap();
            match glsl_to_wgsl(&preprocessed) {
                Ok(_) => {}
                Err(e) => {
                    panic!("NAGA COMPILATION FAILED: {}: {}", path.display(), e);
                }
            }
        }
    }
}
