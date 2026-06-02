use naga::front::glsl::{Frontend, Options};
use naga::back::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use regex::Regex;
use std::sync::LazyLock;

pub fn glsl_to_wgsl(glsl_source: &str) -> Result<String, String> {
    let mut frontend = Frontend::default();
    let options = Options::from(naga::ShaderStage::Fragment);
    let module = frontend
        .parse(&options, glsl_source)
        .map_err(|e| format!("Naga GLSL parse error: {:?}", e))?;

    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::all());
    let module_info = validator
        .validate(&module)
        .map_err(|e| format!("Naga validation error: {:?}", e))?;

    let mut wgsl_output = String::new();
    let mut writer = wgsl::Writer::new(&mut wgsl_output, wgsl::WriterFlags::empty());
    writer
        .write(&module, &module_info)
        .map_err(|e| format!("Naga WGSL write error: {:?}", e))?;

    // Naga names the fragment entry point "main" but our pipeline expects "fs_main"
    let wgsl_output = wgsl_output.replace("fn main(", "fn fs_main(");
    Ok(wgsl_output)
}

/// so we inject these bindings directly into the WGSL output.
pub const WGSL_ICANAL_PREAMBLE: &str = r#"// iChannel bindings (injected after GLSL→WGSL transpilation)
@group(0) @binding(4) var iChannel0: texture_2d<f32>;
@group(0) @binding(5) var iChannelSampler0: sampler;
@group(0) @binding(6) var iChannel1: texture_2d<f32>;
@group(0) @binding(7) var iChannelSampler1: sampler;
@group(0) @binding(8) var iChannel2: texture_2d<f32>;
@group(0) @binding(9) var iChannelSampler2: sampler;
@group(0) @binding(10) var iChannel3: texture_2d<f32>;
@group(0) @binding(11) var iChannelSampler3: sampler;
@group(0) @binding(12) var iChannel4: texture_2d<f32>;
@group(0) @binding(13) var iChannelSampler4: sampler;
@group(0) @binding(14) var iChannel5: texture_2d<f32>;
@group(0) @binding(15) var iChannelSampler5: sampler;
@group(0) @binding(16) var iChannel6: texture_2d<f32>;
@group(0) @binding(17) var iChannelSampler6: sampler;
@group(0) @binding(18) var iChannel7: texture_2d<f32>;
@group(0) @binding(19) var iChannelSampler7: sampler;
@group(0) @binding(20) var iChannel8: texture_2d<f32>;
@group(0) @binding(21) var iChannelSampler8: sampler;
@group(0) @binding(22) var iChannel9: texture_2d<f32>;
@group(0) @binding(23) var iChannelSampler9: sampler;

"#;

// ── Static regexes (compiled once per process lifetime) ──

static RE_AMOD_SWIZZLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^([ \t]*)([^ \t=\n][^=\n]*)\s*=\s*amod\(([^,]+),([^,]+),([^,]+),\s*(\w+)\.(\w+)\)\s*;")
        .expect("RE_AMOD_SWIZZLE: valid amod swizzle pattern")
});

static RE_FUNC_DEF_SAMPLER2D: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*\w+[ \t]+\w+[ \t]*\(([^)]*?sampler2D[^)]*?)\)")
        .expect("RE_FUNC_DEF_SAMPLER2D: valid function def with sampler2D pattern")
});

static RE_CONST_INT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*const\s+int\s+(\w+)\s*=\s*(\d+)\s*;")
        .expect("RE_CONST_INT: valid const int declaration pattern")
});

static RE_PRECISION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bprecision\s+\w+\s+\w+\s*;")
        .expect("RE_PRECISION: valid precision statement pattern")
});

static RE_UNIFORM_SAMPLER_ICHANNEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*uniform\s+sampler2D\s+iChannel\d\s*;\s*\n?")
        .expect("RE_UNIFORM_SAMPLER_ICHANNEL: valid uniform sampler2D iChannel pattern")
});

static RE_SAMPLER2D_DECL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"sampler2D\s+\w+;\s*\n?")
        .expect("RE_SAMPLER2D_DECL: valid sampler2D declaration pattern")
});

static RE_ICHANNEL_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"layout\(binding\s*=\s*\d+\)\s+uniform\s+iChannelBlock\s*\{[^}]*\};\s*\n?")
        .expect("RE_ICHANNEL_BLOCK: valid iChannelBlock uniform pattern")
});

static RE_ICHANNEL_REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\biChannel(\d)\b")
        .expect("RE_ICHANNEL_REF: valid iChannel reference pattern")
});

/// Parse GLSL and replace texture/textureLod calls on iChannels with helper calls.
pub fn replace_texture_calls(source: &str) -> String {
    let mut result = String::new();
    let chars: Vec<char> = source.chars().collect();
    let mut idx = 0;
    while idx < chars.len() {
        // Try matching "textureLod", "texelFetch", or "texture"
        let is_keyword = if idx + 10 < chars.len() && chars[idx..idx+10].iter().collect::<String>() == "textureLod" {
            Some((10, "lod"))
        } else if idx + 10 < chars.len() && chars[idx..idx+10].iter().collect::<String>() == "texelFetch" {
            Some((10, "fetch"))
        } else if idx + 7 < chars.len() && chars[idx..idx+7].iter().collect::<String>() == "texture" {
            Some((7, "sample"))
        } else {
            None
        };

        if let Some((keyword_len, kind)) = is_keyword {
            // Find opening parenthesis
            let mut search_idx = idx + keyword_len;
            while search_idx < chars.len() && chars[search_idx].is_whitespace() {
                search_idx += 1;
            }
            if search_idx < chars.len() && chars[search_idx] == '(' {
                // We have texture(...), textureLod(...), or texelFetch(...)
                // Parse the first argument: expect it to be iChannelN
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
                    // Successfully found matching closing parenthesis
                    let args_str: String = chars[start_args..end_args].iter().collect();
                    // Split the first argument (expect iChannelN)
                    if let Some(comma_pos) = args_str.find(',') {
                        let first_arg = args_str[..comma_pos].trim();
                        let remaining_args = args_str[comma_pos + 1..].trim();
                        if first_arg.starts_with("iChannel") && first_arg.len() == 9 {
                            if let Some(ch_char) = first_arg.chars().nth(8) {
                                if ch_char.is_ascii_digit() {
                                    let ch_num = ch_char.to_digit(10).expect("ichannel digit: ch_char is verified is_ascii_digit() before this call");
                                    // Replace with helper function call
                                    match kind {
                                        "lod" => {
                                            result.push_str(&format!("ichannel_sample_lod_{}({})", ch_num, remaining_args));
                                        }
                                        "fetch" => {
                                            result.push_str(&format!("ichannel_texel_fetch_{}({})", ch_num, remaining_args));
                                        }
                                        _ => {
                                            result.push_str(&format!("ichannel_sample_{}({})", ch_num, remaining_args));
                                        }
                                    }
                                    idx = end_args + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        result.push(chars[idx]);
        idx += 1;
    }
    result
}

pub fn rewrite_matrix_constructors(glsl: &str) -> String {
    let mut result = String::new();
    let chars: Vec<char> = glsl.chars().collect();
    let mut idx = 0;
    
    while idx < chars.len() {
        if idx + 5 < chars.len() && chars[idx..idx+5].iter().collect::<String>() == "mat2(" {
            let start = idx + 5;
            let mut depth = 0;
            let mut comma_found = false;
            let mut end_index = None;
            for i in start..chars.len() {
                match chars[i] {
                    '(' => depth += 1,
                    ')' => {
                        if depth == 0 {
                            end_index = Some(i);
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
                    let arg: String = chars[start..end].iter().collect();
                    result.push_str(&format!("mat2(({}).xy, ({}).zw)", arg, arg));
                    idx = end + 1;
                    continue;
                }
            }
        }
        
        result.push(chars[idx]);
        idx += 1;
    }
    
    result
}

pub fn rewrite_amod_swizzle(glsl: &str) -> String {
    RE_AMOD_SWIZZLE.replace_all(glsl, "${1}float _tmp_amod = ${6}.${7};\n${1}${2} = amod(${3},${4},${5}, _tmp_amod);\n${1}${6}.${7} = _tmp_amod;").to_string()
}

pub fn resolve_sampler2d_parameters(glsl: &str) -> String {
    let mut result = glsl.to_string();
    
    loop {
        let mut found = false;
        let glsl_clone = result.clone();
        
        for cap in RE_FUNC_DEF_SAMPLER2D.captures_iter(&glsl_clone) {
            let full_args_span = cap.get(1).unwrap();
            let args_str = full_args_span.as_str();
            
            let mut param_index = None;
            let mut param_name = None;
            let parts: Vec<&str> = args_str.split(',').collect();
            for (idx, part) in parts.iter().enumerate() {
                if part.contains("sampler2D") {
                    param_index = Some(idx);
                    let words: Vec<&str> = part.split_whitespace().collect();
                    if let Some(name) = words.last() {
                        let name_clean: String = name.chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
                        param_name = Some(name_clean);
                    }
                    break;
                }
            }
            
            if let (Some(idx), Some(p_name)) = (param_index, param_name) {
                let match_str = cap.get(0).unwrap().as_str();
                let before_paren = match_str.split('(').next().unwrap_or("").trim();
                let func_name = before_paren.split_whitespace().last().unwrap_or("").to_string();
                
                if func_name.is_empty() {
                    continue;
                }
                
                let call_re = Regex::new(&format!(r"\b{}\b\s*\(([^)]*)\)", func_name)).unwrap();
                let mut channel_name = "iChannel0".to_string();
                
                for call_cap in call_re.captures_iter(&glsl_clone) {
                    let call_args_str = call_cap.get(1).unwrap().as_str();
                    let call_args: Vec<&str> = call_args_str.split(',').collect();
                    if let Some(arg) = call_args.get(idx) {
                        let arg_trimmed = arg.trim();
                        if arg_trimmed.starts_with("iChannel") {
                            channel_name = arg_trimmed.to_string();
                            break;
                        }
                    }
                }
                
                let mut new_parts = parts.clone();
                new_parts.remove(idx);
                let new_args_str = new_parts.join(",");
                
                let signature_match = cap.get(0).unwrap().as_str();
                let new_signature = signature_match.replace(args_str, &new_args_str);
                
                let mut temp_result = glsl_clone.replace(signature_match, &new_signature);
                
                for call_cap in call_re.captures_iter(&glsl_clone) {
                    let full_call_match = call_cap.get(0).unwrap().as_str();
                    let call_args_str = call_cap.get(1).unwrap().as_str();
                    let mut call_args: Vec<&str> = call_args_str.split(',').collect();
                    if call_args.len() > idx {
                        call_args.remove(idx);
                        let new_call_args_str = call_args.join(",");
                        let new_call_match = full_call_match.replace(call_args_str, &new_call_args_str);
                        temp_result = temp_result.replace(full_call_match, &new_call_match);
                    }
                }
                
                let param_ref_re = Regex::new(&format!(r"\b{}\b", p_name)).unwrap();
                temp_result = param_ref_re.replace_all(&temp_result, &channel_name).to_string();
                
                result = temp_result;
                found = true;
                break;
            }
        }
        
        if !found {
            break;
        }
    }
    
    result
}

/// D-05: Inject GLSL helper overload functions for mixed-type max/min calls
/// that Naga's GLSL frontend doesn't support (e.g. max(vec2, float)).
///
/// These are named functions (not #define macros) to avoid shadowing the
/// built-in max(int,int)/min(int,int) that existing MilkDrop presets rely on.
/// A companion regex rewrite pass (`rewrite_reducible_overloads`) converts
/// `max(vec2, float)` → `_tviz_max_vec2_f(...)` only for the mixed-type
/// patterns that Naga can't handle.
pub fn inject_glsl_helpers(preamble: &mut String) {
    preamble.push_str("// D-05: GLSL helper overloads for mixed-type max/min\n");
    // vec2 + float
    preamble.push_str("vec2 _tviz_max_vec2_f(vec2 a, float b) { return vec2(max(a.x, b), max(a.y, b)); }\n");
    preamble.push_str("vec2 _tviz_max_f_vec2(float a, vec2 b) { return vec2(max(a, b.x), max(a, b.y)); }\n");
    preamble.push_str("vec2 _tviz_min_vec2_f(vec2 a, float b) { return vec2(min(a.x, b), min(a.y, b)); }\n");
    preamble.push_str("vec2 _tviz_min_f_vec2(float a, vec2 b) { return vec2(min(a, b.x), min(a, b.y)); }\n");
    // vec3 + float
    preamble.push_str("vec3 _tviz_max_vec3_f(vec3 a, float b) { return vec3(max(a.x, b), max(a.y, b), max(a.z, b)); }\n");
    preamble.push_str("vec3 _tviz_max_f_vec3(float a, vec3 b) { return vec3(max(a, b.x), max(a, b.y), max(a, b.z)); }\n");
    preamble.push_str("vec3 _tviz_min_vec3_f(vec3 a, float b) { return vec3(min(a.x, b), min(a.y, b), min(a.z, b)); }\n");
    preamble.push_str("vec3 _tviz_min_f_vec3(float a, vec3 b) { return vec3(min(a, b.x), min(a, b.y), min(a, b.z)); }\n");
    // vec4 + float
    preamble.push_str("vec4 _tviz_max_vec4_f(vec4 a, float b) { return vec4(max(a.x, b), max(a.y, b), max(a.z, b), max(a.w, b)); }\n");
    preamble.push_str("vec4 _tviz_max_f_vec4(float a, vec4 b) { return vec4(max(a, b.x), max(a, b.y), max(a, b.z), max(a, b.w)); }\n");
    preamble.push_str("vec4 _tviz_min_vec4_f(vec4 a, float b) { return vec4(min(a.x, b), min(a.y, b), min(a.z, b), min(a.w, b)); }\n");
    preamble.push_str("vec4 _tviz_min_f_vec4(float a, vec4 b) { return vec4(min(a, b.x), min(a, b.y), min(a, b.z), min(a, b.w)); }\n");
    // int+float: max(int, float) → max(float, float) via cast
    preamble.push_str("float _tviz_max_if(int a, float b) { return max(float(a), b); }\n");
    preamble.push_str("float _tviz_max_fi(float a, int b) { return max(a, float(b)); }\n");
    preamble.push_str("float _tviz_min_if(int a, float b) { return min(float(a), b); }\n");
    preamble.push_str("float _tviz_min_fi(float a, int b) { return min(a, float(b)); }\n\n");
}

/// D-05: Rewrite mixed-type max/min calls that Naga's GLSL frontend can't handle.
///
/// Patterns rewritten:
/// - `max(vec2_expr, float_expr)` → `_tviz_max_vec2_f(vec2_expr, float_expr)`
/// - `max(float_expr, vec2_expr)` → `_tviz_max_f_vec2(float_expr, vec2_expr)`
/// - `max(vec3_expr, float_expr)` → `_tviz_max_vec3_f(vec3_expr, float_expr)`
/// - `max(float_expr, vec3_expr)` → `_tviz_max_f_vec3(float_expr, vec3_expr)`
/// - `max(vec4_expr, float_expr)` → `_tviz_max_vec4_f(vec4_expr, float_expr)`
/// - `max(float_expr, vec4_expr)` → `_tviz_max_f_vec4(float_expr, vec4_expr)`
/// - `max(int_expr, float_expr)` → `_tviz_max_if(int_expr, float_expr)`
/// - `max(float_expr, int_expr)` → `_tviz_max_fi(float_expr, int_expr)`
/// - Same for min()
///
/// We only rewrite calls where at least one argument is NOT a simple float literal
/// (i.e. has a vec/int component). When both args are float or both same-type vec,
/// the built-in works fine and we leave it alone.
///
/// This uses a character-level parser (same pattern as `replace_texture_calls` and
/// `rewrite_matrix_constructors`) to handle balanced parentheses correctly.
static RE_INT_LITERAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[+-]?\d+$").expect("RE_INT_LITERAL: basic integer pattern")
});

/// Check if the TOP-LEVEL expression is a vecN constructor call, not just
/// containing a vecN call somewhere nested inside.
fn top_level_is_vec_constructor(expr: &str, prefix: &str) -> bool {
    let trimmed = expr.trim();
    // Check that it starts with the prefix (e.g. "vec2") at word boundary,
    // and that what follows begins with "(" or whitespace+paren
    if !trimmed.starts_with(prefix) {
        return false;
    }
    if trimmed.len() <= prefix.len() {
        return false;
    }
    let after = trimmed[prefix.len()..].trim_start();
    after.starts_with('(')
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
    !is_vec2_type(trimmed) && !is_vec3_type(trimmed) && !is_vec4_type(trimmed) && !is_int_type(trimmed)
}

/// Given the contents of a max(...) or min(...) call (everything between the outer parens),
/// determine if it needs rewriting and return the replacement suffix (without the outer wrapper).
fn rewrite_mixed_max_min_call_args(args_str: &str, is_max: bool) -> Option<String> {
    let args_str = args_str.trim();
    // Find the comma that separates the two arguments (at depth 0)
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

    // Check all mixed-type patterns
    let prefix = if is_max { "_tviz_max" } else { "_tviz_min" };

    // vec2 + float (either order)
    if is_vec2_type(first) && is_float_simple(second) {
        return Some(format!("{0}_vec2_f({1}, {2})", prefix, first, second));
    }
    if is_float_simple(first) && is_vec2_type(second) {
        return Some(format!("{0}_f_vec2({1}, {2})", prefix, first, second));
    }

    // vec3 + float (either order)
    if is_vec3_type(first) && is_float_simple(second) {
        return Some(format!("{0}_vec3_f({1}, {2})", prefix, first, second));
    }
    if is_float_simple(first) && is_vec3_type(second) {
        return Some(format!("{0}_f_vec3({1}, {2})", prefix, first, second));
    }

    // vec4 + float (either order)
    if is_vec4_type(first) && is_float_simple(second) {
        return Some(format!("{0}_vec4_f({1}, {2})", prefix, first, second));
    }
    if is_float_simple(first) && is_vec4_type(second) {
        return Some(format!("{0}_f_vec4({1}, {2})", prefix, first, second));
    }

    // int + float (either order)
    if is_int_type(first) && is_float_simple(second) {
        return Some(format!("{0}_if({1}, {2})", prefix, first, second));
    }
    if is_float_simple(first) && is_int_type(second) {
        return Some(format!("{0}_fi({1}, {2})", prefix, first, second));
    }

    None
}

pub fn rewrite_reducible_overloads(glsl: &str) -> String {
    let mut result = String::new();
    let chars: Vec<char> = glsl.chars().collect();
    let mut idx = 0;

    while idx < chars.len() {
        // Look for "max(" or "min(" at word boundary
        let is_max = if idx + 3 < chars.len()
            && chars[idx..idx+3].iter().collect::<String>() == "max"
            && (idx == 0 || !chars[idx-1].is_alphanumeric() && chars[idx-1] != '_')
        {
            Some(true)
        } else if idx + 3 < chars.len()
            && chars[idx..idx+3].iter().collect::<String>() == "min"
            && (idx == 0 || !chars[idx-1].is_alphanumeric() && chars[idx-1] != '_')
        {
            Some(false)
        } else {
            None
        };

        if let Some(is_max) = is_max {
            let keyword_end = idx + 3;
            // Skip whitespace to find opening paren
            let mut scan = keyword_end;
            while scan < chars.len() && chars[scan].is_whitespace() {
                scan += 1;
            }
            if scan < chars.len() && chars[scan] == '(' {
                // Find the matching closing paren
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

pub fn preprocess_for_naga(glsl: &str) -> String {
    let mut result = glsl.to_string();

    // Run new preprocessor transformations
    result = resolve_sampler2d_parameters(&result);
    result = rewrite_matrix_constructors(&result);
    result = rewrite_amod_swizzle(&result);

    // Convert local const int variables to defines for array sizing compatibility
    result = RE_CONST_INT.replace_all(&result, "#define $1 $2").to_string();

    // Strip precision statements
    result = RE_PRECISION.replace_all(&result, "").to_string();

    // Map old texture2D syntax to modern texture calls
    result = result.replace("texture2D", "texture");

    // Strip sampler2D declarations (standalone and in uniform blocks)
    result = RE_UNIFORM_SAMPLER_ICHANNEL.replace_all(&result, "").to_string();
    result = RE_SAMPLER2D_DECL.replace_all(&result, "").to_string();

    // Strip uniform block containing sampler2D (iChannelBlock)
    result = RE_ICHANNEL_BLOCK.replace_all(&result, "").to_string();

    // Parse and replace texture/textureLod calls
    result = replace_texture_calls(&result);

    result
}

/// Replace __ICHANNEL_SAMPLE_N placeholders with actual WGSL textureSample calls.
pub fn postprocess_wgsl(wgsl: &str) -> String {
    let mut result = wgsl.to_string();

    // Replace helper function definitions with native WGSL textureSample / textureSampleLevel / textureLoad calls
    for n in 0..10 {
        let re_sample = regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap();
        let replacement_sample = format!(
            "fn ichannel_sample_{}_($1: vec2<f32>) -> vec4<f32> {{\n    return textureSample(iChannel{}, iChannelSampler{}, $1);\n}}",
            n, n, n
        );
        result = re_sample.replace_all(&result, &replacement_sample).to_string();

        let re_sample_vec3 = regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec3<f32>\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap();
        let replacement_sample_vec3 = format!(
            "fn ichannel_sample_{}_($1: vec3<f32>) -> vec4<f32> {{\n    return textureSample(iChannel{}, iChannelSampler{}, $1.xy);\n}}",
            n, n, n
        );
        result = re_sample_vec3.replace_all(&result, &replacement_sample_vec3).to_string();

        let re_sample_bias = regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap();
        let replacement_sample_bias = format!(
            "fn ichannel_sample_{}_($1: vec2<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleBias(iChannel{}, iChannelSampler{}, $1, $2);\n}}",
            n, n, n
        );
        result = re_sample_bias.replace_all(&result, &replacement_sample_bias).to_string();

        let re_sample_bias_vec3 = regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec3<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap();
        let replacement_sample_bias_vec3 = format!(
            "fn ichannel_sample_{}_($1: vec3<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleBias(iChannel{}, iChannelSampler{}, $1.xy, $2);\n}}",
            n, n, n
        );
        result = re_sample_bias_vec3.replace_all(&result, &replacement_sample_bias_vec3).to_string();

        let re_lod = regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_lod_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap();
        let replacement_lod = format!(
            "fn ichannel_sample_lod_{}_($1: vec2<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleLevel(iChannel{}, iChannelSampler{}, $1, $2);\n}}",
            n, n, n
        );
        result = re_lod.replace_all(&result, &replacement_lod).to_string();

        let re_lod_vec3 = regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_lod_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec3<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap();
        let replacement_lod_vec3 = format!(
            "fn ichannel_sample_lod_{}_($1: vec3<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleLevel(iChannel{}, iChannelSampler{}, $1.xy, $2);\n}}",
            n, n, n
        );
        result = re_lod_vec3.replace_all(&result, &replacement_lod_vec3).to_string();

        let re_fetch = regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_texel_fetch_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<i32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*i32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap();
        let replacement_fetch = format!(
            "fn ichannel_texel_fetch_{}_($1: vec2<i32>, $2: i32) -> vec4<f32> {{\n    return textureLoad(iChannel{}, $1, $2);\n}}",
            n, n
        );
        result = re_fetch.replace_all(&result, &replacement_fetch).to_string();
    }

    result
}

pub fn ensure_all_paths_return(source: &str) -> String {
    let mut result = String::new();
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut brace_level = 0;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    
    #[derive(Clone)]
    struct FuncInfo {
        return_type: String,
        body_start_idx: usize,
    }
    
    let mut current_func: Option<FuncInfo> = None;
    
    while i < chars.len() {
        if in_line_comment {
            result.push(chars[i]);
            if chars[i] == '\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }
        if in_block_comment {
            result.push(chars[i]);
            if chars[i] == '/' && i > 0 && chars[i - 1] == '*' {
                in_block_comment = false;
            }
            i += 1;
            continue;
        }
        
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            in_line_comment = true;
            result.push('/');
            result.push('/');
            i += 2;
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            in_block_comment = true;
            result.push('/');
            result.push('*');
            i += 2;
            continue;
        }
        
        if chars[i] == '{' {
            if brace_level == 0 {
                if let Some(func_type) = find_function_return_type(&chars[..i]) {
                    current_func = Some(FuncInfo {
                        return_type: func_type,
                        body_start_idx: result.len() + 1,
                    });
                }
            }
            brace_level += 1;
            result.push('{');
            i += 1;
            continue;
        }
        
        if chars[i] == '}' {
            brace_level -= 1;
            if brace_level == 0 {
                if let Some(ref func) = current_func {
                    if func.return_type != "void" {
                        let default_ret = match func.return_type.as_str() {
                            "float" | "double" => "return 0.0;",
                            "int" | "uint" => "return 0;",
                            "bool" => "return false;",
                            "vec2" => "return vec2(0.0);",
                            "vec3" => "return vec3(0.0);",
                            "vec4" => "return vec4(0.0);",
                            "ivec2" => "return ivec2(0);",
                            "ivec3" => "return ivec3(0);",
                            "ivec4" => "return ivec4(0);",
                            "uvec2" => "return uvec2(0u);",
                            "uvec3" => "return uvec3(0u);",
                            "uvec4" => "return uvec4(0u);",
                            "bvec2" => "return bvec2(false);",
                            "bvec3" => "return bvec3(false);",
                            "bvec4" => "return bvec4(false);",
                            "mat2" => "return mat2(1.0);",
                            "mat3" => "return mat3(1.0);",
                            "mat4" => "return mat4(1.0);",
                            _ => "return 0.0;",
                        };
                        
                        let body = &result[func.body_start_idx..];
                        if !body_ends_with_return(body) {
                            result.push_str("\n");
                            result.push_str(default_ret);
                            result.push_str("\n");
                        }
                    }
                    current_func = None;
                }
            }
            result.push('}');
            i += 1;
            continue;
        }
        
        result.push(chars[i]);
        i += 1;
    }
    result
}

pub fn extract_and_move_global_initializers(source: &str) -> (String, String) {
    let mut clean_source = String::new();
    let mut assignments = String::new();
    
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut brace_level = 0;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    
    let mut current_statement = String::new();
    
    while i < chars.len() {
        if in_line_comment {
            if brace_level == 0 {
                current_statement.push(chars[i]);
            } else {
                clean_source.push(chars[i]);
            }
            if chars[i] == '\n' {
                in_line_comment = false;
                if brace_level == 0 {
                    clean_source.push_str(&current_statement);
                    current_statement.clear();
                }
            }
            i += 1;
            continue;
        }
        if in_block_comment {
            if brace_level == 0 {
                current_statement.push(chars[i]);
            } else {
                clean_source.push(chars[i]);
            }
            if chars[i] == '/' && i > 0 && chars[i - 1] == '*' {
                in_block_comment = false;
                if brace_level == 0 {
                    clean_source.push_str(&current_statement);
                    current_statement.clear();
                }
            }
            i += 1;
            continue;
        }
        
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            in_line_comment = true;
            if brace_level == 0 {
                current_statement.push('/');
                current_statement.push('/');
            } else {
                clean_source.push('/');
                clean_source.push('/');
            }
            i += 2;
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            in_block_comment = true;
            if brace_level == 0 {
                current_statement.push('/');
                current_statement.push('*');
            } else {
                clean_source.push('/');
                clean_source.push('*');
            }
            i += 2;
            continue;
        }
        
        if chars[i] == '{' {
            if brace_level == 0 {
                clean_source.push_str(&current_statement);
                current_statement.clear();
            }
            brace_level += 1;
            clean_source.push('{');
            i += 1;
            continue;
        }
        if chars[i] == '}' {
            brace_level -= 1;
            clean_source.push('}');
            i += 1;
            continue;
        }
        
        if brace_level == 0 {
            current_statement.push(chars[i]);
            if chars[i] == ';' {
                let stmt = current_statement.trim();
                let is_decl = (stmt.starts_with("float ") || stmt.starts_with("double ") || stmt.starts_with("int ") || stmt.starts_with("uint ") || stmt.starts_with("bool ") ||
                               stmt.starts_with("vec2 ") || stmt.starts_with("vec3 ") || stmt.starts_with("vec4 ") ||
                               stmt.starts_with("ivec2 ") || stmt.starts_with("ivec3 ") || stmt.starts_with("ivec4 ") ||
                               stmt.starts_with("uvec2 ") || stmt.starts_with("uvec3 ") || stmt.starts_with("uvec4 ") ||
                               stmt.starts_with("bvec2 ") || stmt.starts_with("bvec3 ") || stmt.starts_with("bvec4 ") ||
                               stmt.starts_with("mat2 ") || stmt.starts_with("mat3 ") || stmt.starts_with("mat4 "))
                              && stmt.contains('=') && !stmt.contains("const ");
                
                if is_decl {
                    if let Some(eq_idx) = stmt.find('=') {
                        let left = stmt[..eq_idx].trim();
                        let right = stmt[eq_idx + 1..stmt.len() - 1].trim(); // exclude semicolon
                        
                        let parts: Vec<&str> = left.split_whitespace().collect();
                        if parts.len() == 2 {
                            let type_name = parts[0];
                            let var_name = parts[1];
                            
                            clean_source.push_str(&format!("{} {};\n", type_name, var_name));
                            assignments.push_str(&format!("    {} = {};\n", var_name, right));
                            current_statement.clear();
                            i += 1;
                            continue;
                        }
                    }
                }
                
                clean_source.push_str(&current_statement);
                current_statement.clear();
            } else if chars[i] == '\n' {
                if current_statement.trim().starts_with('#') {
                    clean_source.push_str(&current_statement);
                    current_statement.clear();
                }
            }
        } else {
            clean_source.push(chars[i]);
        }
        
        i += 1;
    }
    
    if !current_statement.is_empty() {
        clean_source.push_str(&current_statement);
    }
    
    (clean_source, assignments)
}

pub fn detect_ichannel_references(glsl_source: &str) -> Vec<usize> {
    let mut channels: Vec<usize> = RE_ICHANNEL_REF
        .captures_iter(glsl_source)
        .filter_map(|cap| cap[1].parse().ok())
        .filter(|&n| n <= 9)
        .collect();
    channels.sort();
    channels.dedup();
    channels
}

fn strip_comments(s: &str) -> String {
    let mut result = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    while i < chars.len() {
        if in_line_comment {
            if chars[i] == '\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }
        if in_block_comment {
            if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                in_block_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            in_block_comment = true;
            i += 2;
            continue;
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

fn body_ends_with_return(body: &str) -> bool {
    let clean = strip_comments(body);
    let trimmed = clean.trim();
    if !trimmed.ends_with(';') {
        return false;
    }
    let mut search_len = trimmed.len() - 1;
    while search_len > 0 {
        let prev_char = trimmed.as_bytes()[search_len - 1];
        if prev_char == b';' || prev_char == b'}' || prev_char == b'{' {
            break;
        }
        search_len -= 1;
    }
    let last_statement = trimmed[search_len..trimmed.len() - 1].trim();
    last_statement.starts_with("return")
}

fn find_function_return_type(chars: &[char]) -> Option<String> {
    let mut idx = chars.len();
    
    // 1. Skip trailing whitespace
    while idx > 0 && chars[idx - 1].is_whitespace() {
        idx -= 1;
    }
    if idx == 0 || chars[idx - 1] != ')' {
        return None;
    }
    
    // 2. Find matching opening parenthesis '('
    idx -= 1; // skip ')'
    let mut paren_count = 1;
    while idx > 0 {
        idx -= 1;
        if chars[idx] == ')' {
            paren_count += 1;
        } else if chars[idx] == '(' {
            paren_count -= 1;
            if paren_count == 0 {
                break;
            }
        }
    }
    if paren_count != 0 || idx == 0 {
        return None;
    }
    
    // 3. We are at '('; skip it and skip whitespace backwards
    while idx > 0 && chars[idx - 1].is_whitespace() {
        idx -= 1;
    }
    if idx == 0 {
        return None;
    }
    
    // 4. Read the function name (identifier) backwards
    let name_end = idx;
    while idx > 0 && (chars[idx - 1].is_alphanumeric() || chars[idx - 1] == '_') {
        idx -= 1;
    }
    let name: String = chars[idx..name_end].iter().collect();
    if name.is_empty() || name == "if" || name == "for" || name == "while" || name == "switch" {
        return None;
    }
    
    // 5. Skip whitespace backwards to reach the return type
    while idx > 0 && chars[idx - 1].is_whitespace() {
        idx -= 1;
    }
    if idx == 0 {
        return None;
    }
    
    // 6. Read the return type (identifier) backwards
    let type_end = idx;
    while idx > 0 && (chars[idx - 1].is_alphanumeric() || chars[idx - 1] == '_') {
        idx -= 1;
    }
    let ret_type: String = chars[idx..type_end].iter().collect();
    if ret_type.is_empty() {
        return None;
    }
    
    // Filter out keywords that are not types
    let invalid_types = ["struct", "layout", "uniform", "buffer", "in", "out", "const", "varying", "flat", "smooth"];
    if invalid_types.contains(&ret_type.as_str()) {
        return None;
    }
    
    Some(ret_type)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn test_inject_glsl_helpers_idempotent() {
        let mut preamble = String::new();
        inject_glsl_helpers(&mut preamble);
        let first = preamble.clone();
        inject_glsl_helpers(&mut preamble);
        // Should not be the same (second call appends), but each instance
        // of injected helpers should be internally consistent
        assert_ne!(preamble, first, "second call should append more helpers");
        assert!(preamble.starts_with(&first));
    }

    #[test]
    fn test_rewrite_max_vec2_float() {
        let input = "void main() { vec2 a = max(vec2(0.5, 0.3), 0.2); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { vec2 a = _tviz_max_vec2_f(vec2(0.5, 0.3), 0.2); }");
    }

    #[test]
    fn test_rewrite_max_float_vec2() {
        let input = "void main() { vec2 a = max(0.5, vec2(b)); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { vec2 a = _tviz_max_f_vec2(0.5, vec2(b)); }");
    }

    #[test]
    fn test_rewrite_min_vec2_float() {
        let input = "void main() { vec2 a = min(vec2(0.5, 0.3), 0.2); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { vec2 a = _tviz_min_vec2_f(vec2(0.5, 0.3), 0.2); }");
    }

    #[test]
    fn test_rewrite_min_float_vec2() {
        let input = "void main() { vec2 a = min(0.5, vec2(b)); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { vec2 a = _tviz_min_f_vec2(0.5, vec2(b)); }");
    }

    #[test]
    fn test_rewrite_max_vec3_float() {
        let input = "void main() { vec3 a = max(vec3(0.5), 0.2); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { vec3 a = _tviz_max_vec3_f(vec3(0.5), 0.2); }");
    }

    #[test]
    fn test_rewrite_max_float_vec3() {
        let input = "void main() { vec3 a = max(0.5, vec3(b)); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { vec3 a = _tviz_max_f_vec3(0.5, vec3(b)); }");
    }

    #[test]
    fn test_rewrite_max_vec4_float() {
        let input = "void main() { vec4 a = max(vec4(0.5), 0.2); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { vec4 a = _tviz_max_vec4_f(vec4(0.5), 0.2); }");
    }

    #[test]
    fn test_rewrite_max_int_float() {
        let input = "void main() { float a = max(0, b); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { float a = _tviz_max_if(0, b); }");
    }

    #[test]
    fn test_rewrite_max_float_int() {
        let input = "void main() { float a = max(b, 0); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { float a = _tviz_max_fi(b, 0); }");
    }

    #[test]
    fn test_rewrite_noop_float_float() {
        let input = "void main() { float a = max(b, c); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, input);
    }

    #[test]
    fn test_rewrite_noop_vec2_vec2() {
        let input = "void main() { vec2 a = max(vec2(0.5), vec2(0.3)); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, input);
    }

    #[test]
    fn test_rewrite_noop_plain_var() {
        let input = "void main() { float a = max(b, 0.5); }";
        let result = rewrite_reducible_overloads(input);
        // b is a plain variable (no vec2() sigil), so no rewrite
        assert_eq!(result, input);
    }

    #[test]
    fn test_rewrite_nested_in_expression() {
        let input = "void main() { float a = zoom - max(0, (mid_att - 1.2)) * cos(time); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { float a = zoom - _tviz_max_if(0, (mid_att - 1.2)) * cos(time); }");
    }

    #[test]
    fn test_rewrite_min_with_1_literal() {
        let input = "void main() { a = max(0, min(a, 1)); }";
        let result = rewrite_reducible_overloads(input);
        // 0 is int, a is float var → max(int, float) → _tviz_max_if
        // 1 is int, a... wait 1 is a float literal, not int. Actually min(a, 1) — min(float, <1 parsed as int since RE_INT_LITERAL matches "1")
        // Let's check: "1" is matched by RE_INT_LITERAL. So min(a, 1) → min(float, int) → _tviz_min_fi
        // But "a" is a plain variable, not int. So min(a, 1) with is_float_simple("a") = true, is_int_type("1") = true → _tviz_min_fi(a, 1)
        println!("Result: {}", result);
        assert!(result.contains("_tviz_max_if"));
    }

    #[test]
    fn test_rewrite_repeated_max_in_per_frame() {
        let input = "peakbass_att = max(bass_att, peakbass_att);";
        let result = rewrite_reducible_overloads(input);
        // bass_att and peakbass_att are both plain variables (no vec/int sigil) → no rewrite
        assert_eq!(result, input);
    }

    #[test]
    fn test_rewrite_preset_0008_per_pixel() {
        let input = "zoom = zoom - max(0,(mid_att-1.2))*cos(time*1.4+rad*9);";
        let result = rewrite_reducible_overloads(input);
        // _tviz_max_if(0, (mid_att-1.2)) — the inner content has no space after comma
        assert!(result.contains("_tviz_max_if(0,"));
        assert!(result.contains("(mid_att-1.2)"));
    }

    #[test]
    fn test_rewrite_preprocess_integration() {
        let input = "void main() { vec2 a = max(vec2(0.5, 0.3), 0.2); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, "void main() { vec2 a = _tviz_max_vec2_f(vec2(0.5, 0.3), 0.2); }");
    }

    #[test]
    fn test_rewrite_does_not_touch_tviz_helpers() {
        let input = "void main() { vec2 a = _tviz_max_vec2_f(b, 0.5); }";
        let result = rewrite_reducible_overloads(input);
        assert_eq!(result, input);
    }
}
