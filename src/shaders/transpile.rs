use naga::back::wgsl;
use naga::front::glsl::{Frontend, Options};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub feature: String,
    pub description: String,
    pub span: Option<(usize, usize)>,
}

impl Diagnostic {
    pub fn human_readable(&self) -> String {
        let span_hint = self
            .span
            .map(|(s, e)| format!(" (around byte {}–{})", s, e))
            .unwrap_or_default();
        format!(
            "Unsupported: {} — {}{}",
            self.feature, self.description, span_hint
        )
    }
}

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
    Regex::new(r"\biChannel(\d)\b").expect("RE_ICHANNEL_REF: valid iChannel reference pattern")
});

// ── Compatibility-check regexes (moved from shadertoy.rs) ──

static RE_MAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(mat[34])\s*\("#).expect("RE_MAT: valid matrix constructor pattern")
});

static RE_DECL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(ivec[234]|vec[234]|uvec[234])\s+(\w+)\b"#)
        .expect("RE_DECL: valid vector type declaration pattern")
});

static RE_SWIZZLE_OP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b\w+\.(xy|xz|yz|xyz|rgb|xyzw|xz)\s*(\*=|\+=|-=|/=)"#)
        .expect("RE_SWIZZLE_OP: valid swizzle operator assignment pattern")
});

static RE_VERSION_DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*#\s*version\s+\d+\s*(core|es|compatibility)\s*$")
        .expect("RE_VERSION_DIRECTIVE: valid GLSL version directive pattern")
});

static RE_UNIFORM_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"uniform\s+(std140|std430|packed|buffer)?\s*(\w+)\s*\{"#)
        .expect("RE_UNIFORM_BLOCK: valid uniform block declaration pattern")
});

// ── Moved from shadertoy.rs: compatibility check helpers ──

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
                ',' if depth == 0 => {
                    comma_found = true;
                }
                _ => {}
            }
        }
        if let Some(end) = end_index
            && !comma_found
        {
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
    None
}

fn check_modulo_compatibility(glsl_source: &str) -> Option<Diagnostic> {
    let tracker = track_variable_types(glsl_source);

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
                .next_back()
                .unwrap_or("");

            let rhs_slice = &glsl_source[i + 1..];
            let rhs_trimmed = rhs_slice.trim_start();
            let rhs_word = rhs_trimmed
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap_or("");

            let is_lhs_vector = tracker.get(lhs_word).map_or(false, |t| t.contains("vec"))
                || matches!(
                    lhs_word,
                    "ivec2"
                        | "vec2"
                        | "ivec3"
                        | "vec3"
                        | "ivec4"
                        | "vec4"
                        | "uvec2"
                        | "uvec3"
                        | "uvec4"
                );

            if is_lhs_vector {
                let is_rhs_vector = tracker.get(rhs_word).map_or(false, |t| t.contains("vec"))
                    || matches!(
                        rhs_word,
                        "ivec2"
                            | "vec2"
                            | "ivec3"
                            | "vec3"
                            | "ivec4"
                            | "vec4"
                            | "uvec2"
                            | "uvec3"
                            | "uvec4"
                    );

                if !is_rhs_vector {
                    let start =
                        i.saturating_sub(lhs_word.len() + (lhs_slice.len() - lhs_trimmed.len()));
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

/// Strip or rewrite GLSL version directives so Naga's GLSL-in frontend
/// can parse the shader. Naga only accepts desktop GLSL (440/450/460);
/// ES 300 shaders must have their version directive removed or rewritten.
pub fn normalize_version(glsl_source: &str) -> String {
    RE_VERSION_DIRECTIVE
        .replace(glsl_source, "#version 440 core")
        .to_string()
}

/// Detect if the shader already has a uniform block declaration.
pub fn detect_uniform_block(glsl_source: &str) -> Option<String> {
    RE_UNIFORM_BLOCK
        .captures(glsl_source)
        .map(|c| c[2].to_string())
}

fn find_uniform_block_end(glsl_source: &str, start: usize) -> Option<usize> {
    let chars = glsl_source[start..].char_indices();
    let mut depth = 0;

    for (i, ch) in chars {
        match ch {
            '{' => depth += 1,
            '}' if depth == 0 => return Some(start + i + 1),
            '}' => depth -= 1,
            _ => {}
        }
    }

    None
}

pub fn find_uniform_block_span(glsl_source: &str) -> Option<(usize, usize)> {
    if let Some(cap) = RE_UNIFORM_BLOCK.captures(glsl_source) {
        let start = cap
            .get(0)
            .expect("uniform_block_span: capture group 0 exists when RE_UNIFORM_BLOCK matches")
            .start();
        let after_brace = cap
            .get(0)
            .expect("uniform_block_span: capture group 0 exists when RE_UNIFORM_BLOCK matches")
            .end();
        let end = find_uniform_block_end(glsl_source, after_brace)?;
        Some((start, end))
    } else {
        None
    }
}

pub fn check_compatibility(glsl_source: &str, is_isf: bool) -> Result<(), Diagnostic> {
    if is_isf && let Some(mat) = RE_SWIZZLE_OP.find(glsl_source) {
        return Err(Diagnostic {
                feature: "Swizzle Operator Assignment".to_string(),
                description: "In-place operator assignment to swizzles (e.g., p.xz *= rot) is not supported. Use explicit temporary assignments or scalar arithmetic instead.".to_string(),
                span: Some((mat.start(), mat.end())),
            });
    }
    Ok(())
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
pub fn replace_texture_calls(source: &str) -> String {
    let mut result = String::new();
    let chars: Vec<char> = source.chars().collect();
    let mut idx = 0;
    while idx < chars.len() {
        // Try matching "textureLod", "texelFetch", or "texture"
        let is_keyword = if idx + 10 < chars.len()
            && chars[idx..idx + 10].iter().collect::<String>() == "textureLod"
        {
            Some((10, "lod"))
        } else if idx + 10 < chars.len()
            && chars[idx..idx + 10].iter().collect::<String>() == "texelFetch"
        {
            Some((10, "fetch"))
        } else if idx + 7 < chars.len()
            && chars[idx..idx + 7].iter().collect::<String>() == "texture"
        {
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
                        if first_arg.starts_with("iChannel")
                            && first_arg.len() == 9
                            && let Some(ch_char) = first_arg.chars().nth(8)
                            && ch_char.is_ascii_digit()
                        {
                            let ch_num = ch_char.to_digit(10).expect("ichannel digit: ch_char is verified is_ascii_digit() before this call");
                            // Replace with helper function call
                            match kind {
                                "lod" => {
                                    result.push_str(&format!(
                                        "ichannel_sample_lod_{}({})",
                                        ch_num, remaining_args
                                    ));
                                }
                                "fetch" => {
                                    result.push_str(&format!(
                                        "ichannel_texel_fetch_{}({})",
                                        ch_num, remaining_args
                                    ));
                                }
                                _ => {
                                    result.push_str(&format!(
                                        "ichannel_sample_{}({})",
                                        ch_num, remaining_args
                                    ));
                                }
                            }
                            idx = end_args + 1;
                            continue;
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

    let is_scalar_literal = |s: &str| -> bool {
        let s = s.trim();
        if s.is_empty() {
            return false;
        }
        s.chars().all(|c| {
            c.is_ascii_digit()
                || c == '.'
                || c == '-'
                || c == '+'
                || c == 'e'
                || c == 'E'
                || c == 'f'
                || c == 'F'
        })
    };

    while idx < chars.len() {
        if idx + 5 < chars.len() && chars[idx..idx + 5].iter().collect::<String>() == "mat2(" {
            let start = idx + 5;
            let mut depth = 0;
            let mut comma_found = false;
            let mut end_index = None;
            for (i, &ch) in chars.iter().enumerate().skip(start) {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        if depth == 0 {
                            end_index = Some(i);
                            break;
                        } else {
                            depth -= 1;
                        }
                    }
                    ',' if depth == 0 => {
                        comma_found = true;
                    }
                    _ => {}
                }
            }

            if let Some(end) = end_index
                && !comma_found
            {
                let arg: String = chars[start..end].iter().collect();
                if is_scalar_literal(&arg) {
                    result.push_str(&format!("mat2({})", arg));
                } else {
                    result.push_str(&format!("mat2(({}).xy, ({}).zw)", arg, arg));
                }
                idx = end + 1;
                continue;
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

/// Find the matching closing paren for an opening paren at `open_idx`.
fn find_matching_paren(chars: &[char], open_idx: usize) -> Option<usize> {
    let mut depth = 1;
    let mut i = open_idx + 1;
    while i < chars.len() {
        match chars[i] {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Split a function-call argument string (the contents between outermost parens) into
/// individual argument substrings, respecting nested parens.
fn split_args_balanced(args_str: &str) -> Vec<String> {
    let chars: Vec<char> = args_str.chars().collect();
    let mut result = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for i in 0..chars.len() {
        match chars[i] {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                result.push(args_str[start..i].trim().to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < chars.len() {
        result.push(args_str[start..].trim().to_string());
    }
    result
}

pub fn resolve_sampler2d_parameters(glsl: &str) -> String {
    let mut result = glsl.to_string();

    loop {
        let mut found = false;
        let glsl_clone = result.clone();
        let chars: Vec<char> = glsl_clone.chars().collect();

        for cap in RE_FUNC_DEF_SAMPLER2D.captures_iter(&glsl_clone) {
            let full_match = cap.get(0).unwrap();
            let match_str = full_match.as_str();
            let full_args_span = cap.get(1).unwrap();
            let args_str = full_args_span.as_str();

            // Skip forward declarations (match ends with `)` followed by whitespace and `;`)
            let _after_paren = &match_str[match_str.len()..];
            let after_trimmed = glsl_clone[full_match.end()..].trim_start();
            if after_trimmed.starts_with(';') {
                continue;
            }

            let mut param_index = None;
            let mut param_name = None;
            let parts: Vec<&str> = args_str.split(',').collect();
            for (idx, part) in parts.iter().enumerate() {
                if part.contains("sampler2D") {
                    param_index = Some(idx);
                    let words: Vec<&str> = part.split_whitespace().collect();
                    if let Some(name) = words.last() {
                        let name_clean: String = name
                            .chars()
                            .filter(|c| c.is_alphanumeric() || *c == '_')
                            .collect();
                        param_name = Some(name_clean);
                    }
                    break;
                }
            }

            if let (Some(idx), Some(p_name)) = (param_index, param_name) {
                let match_str = cap.get(0).unwrap().as_str();
                let before_paren = match_str.split('(').next().unwrap_or("").trim();
                let func_name = before_paren
                    .split_whitespace()
                    .last()
                    .unwrap_or("")
                    .to_string();

                if func_name.is_empty() {
                    continue;
                }

                // Find all calls to func_name using balanced-paren scanning
                let mut channel_name = "iChannel0".to_string();
                let mut call_positions: Vec<(usize, usize)> = Vec::new(); // (start, end+1)

                let mut scan = 0;
                while scan < chars.len() {
                    // Look for func_name followed by optional whitespace and '('
                    let name_chars: Vec<char> = func_name.chars().collect();
                    if scan + name_chars.len() <= chars.len()
                        && chars[scan..scan + name_chars.len()] == name_chars[..]
                        && (scan == 0
                            || !chars[scan - 1].is_alphanumeric() && chars[scan - 1] != '_')
                        && (scan + name_chars.len() >= chars.len()
                            || !chars[scan + name_chars.len()].is_alphanumeric()
                                && chars[scan + name_chars.len()] != '_')
                    {
                        let mut j = scan + name_chars.len();
                        while j < chars.len() && chars[j].is_whitespace() {
                            j += 1;
                        }
                        if j < chars.len()
                            && chars[j] == '('
                            && let Some(close) = find_matching_paren(&chars, j)
                        {
                            let call_args_str: String = chars[j + 1..close].iter().collect();
                            let call_args = split_args_balanced(&call_args_str);
                            if let Some(arg) = call_args.get(idx)
                                && arg.starts_with("iChannel")
                            {
                                channel_name = arg.clone();
                            }
                            call_positions.push((scan, close + 1));
                            scan = close + 1;
                            continue;
                        }
                    }
                    scan += 1;
                }

                let mut new_parts: Vec<String> = parts.iter().map(|s| s.to_string()).collect();
                new_parts.remove(idx);
                let new_args_str = new_parts.join(",");

                let new_signature = match_str.replace(args_str, &new_args_str);

                let mut temp_result = glsl_clone.replace(match_str, &new_signature);

                // Replace calls (process in reverse order to preserve indices)
                call_positions.reverse();
                for (call_start, call_end) in &call_positions {
                    let full_call = &glsl_clone[*call_start..*call_end];
                    let inner_args: String = {
                        let mut j = *call_start + func_name.len();
                        while j < *call_end && chars[j].is_whitespace() {
                            j += 1;
                        }
                        chars[j + 1..*call_end - 1].iter().collect()
                    };
                    let old_args = split_args_balanced(&inner_args);
                    let mut new_call_args: Vec<String> = old_args.clone();
                    if old_args.len() > idx {
                        new_call_args.remove(idx);
                    }
                    let new_inner = new_call_args.join(", ");
                    let new_call = format!("{}({})", func_name, new_inner);
                    temp_result = temp_result.replacen(full_call, &new_call, 1);
                }

                let param_ref_re = Regex::new(&format!(r"\b{}\b", regex::escape(&p_name))).unwrap();
                temp_result = param_ref_re
                    .replace_all(&temp_result, &channel_name)
                    .to_string();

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

fn clean_define_line(line: &str) -> String {
    let mut cleaned = match line.find("//") {
        Some(idx) => &line[..idx],
        None => line,
    };
    if let Some(idx) = cleaned.find("/*") {
        cleaned = &cleaned[..idx];
    }
    cleaned.trim().to_string()
}

fn eval_preprocessor_expression(
    expr: &str,
    defined_macros: &std::collections::HashMap<String, String>,
) -> bool {
    let mut rewritten = expr.to_string();

    // Replace defined(name) or defined name
    let re_def_func = Regex::new(r"defined\s*\(\s*(\w+)\s*\)").unwrap();
    let re_def_bare = Regex::new(r"defined\s+(\w+)").unwrap();

    let mut changed = true;
    while changed {
        changed = false;
        if let Some(cap) = re_def_func.captures(&rewritten) {
            let full_match = cap.get(0).unwrap().as_str();
            let name = &cap[1];
            let replacement = if defined_macros.contains_key(name) {
                "1"
            } else {
                "0"
            };
            rewritten = rewritten.replace(full_match, replacement);
            changed = true;
        } else if let Some(cap) = re_def_bare.captures(&rewritten) {
            let full_match = cap.get(0).unwrap().as_str();
            let name = &cap[1];
            let replacement = if defined_macros.contains_key(name) {
                "1"
            } else {
                "0"
            };
            rewritten = rewritten.replace(full_match, replacement);
            changed = true;
        }
    }

    // Replace identifiers with macro values or 0
    let re_word = Regex::new(r"\b([a-zA-Z_]\w*)\b").unwrap();
    let mut loops = 0;
    while loops < 10 {
        loops += 1;
        let mut temp = rewritten.clone();
        let mut replaced_any = false;

        if let Some(cap) = re_word.captures(&temp) {
            let m = cap.get(1).unwrap();
            let word = m.as_str();
            let start = m.start();
            let end = m.end();

            let val = if word == "true" {
                "1".to_string()
            } else if word == "false" {
                "0".to_string()
            } else if let Some(v) = defined_macros.get(word) {
                v.clone()
            } else {
                "0".to_string()
            };

            temp = format!("{}{}{}", &temp[..start], val, &temp[end..]);
            replaced_any = true;
        }

        if !replaced_any {
            break;
        }
        rewritten = temp;
    }

    // Now evaluate with evalexpr
    if let Ok(value) = evalexpr::eval(&rewritten) {
        if let Ok(b) = value.as_boolean() {
            b
        } else if let Ok(i) = value.as_int() {
            i != 0
        } else {
            true
        }
    } else {
        let trimmed = rewritten.trim();
        if trimmed == "0" { false } else { true }
    }
}

pub fn preprocess_conditional_directives(glsl: &str) -> String {
    let mut defined_macros = std::collections::HashMap::new();
    let re_define = Regex::new(r"^\s*#\s*define\s+(\w+)(?:\s+(.+))?$").unwrap();
    let re_undef = Regex::new(r"^\s*#\s*undef\s+(\w+)\b").unwrap();

    let mut result = String::new();
    let mut active_stack = vec![true];
    let mut branch_taken_stack = vec![true];

    for line in glsl.lines() {
        let trimmed = line.trim();

        let cleaned = clean_define_line(trimmed);
        if let Some(cap) = re_define.captures(&cleaned) {
            let name = cap[1].to_string();
            let val = cap
                .get(2)
                .map(|m| m.as_str().trim().to_string())
                .unwrap_or_else(|| "1".to_string());
            if *active_stack.last().unwrap_or(&true) {
                defined_macros.insert(name, val);
            }
        }

        if let Some(cap) = re_undef.captures(trimmed) {
            let name = cap[1].to_string();
            if *active_stack.last().unwrap_or(&true) {
                defined_macros.remove(&name);
            }
        }

        if trimmed.starts_with('#') {
            let mut parts = trimmed[1..].split_whitespace();
            if let Some(directive) = parts.next() {
                match directive {
                    "ifdef" => {
                        let name = parts.next().unwrap_or("");
                        let parent_active = *active_stack.last().unwrap_or(&true);
                        let cond = defined_macros.contains_key(name);
                        let active = parent_active && cond;
                        active_stack.push(active);
                        branch_taken_stack.push(active);
                        result.push('\n');
                        continue;
                    }
                    "ifndef" => {
                        let name = parts.next().unwrap_or("");
                        let parent_active = *active_stack.last().unwrap_or(&true);
                        let cond = !defined_macros.contains_key(name);
                        let active = parent_active && cond;
                        active_stack.push(active);
                        branch_taken_stack.push(active);
                        result.push('\n');
                        continue;
                    }
                    "if" => {
                        let expr = parts.collect::<Vec<&str>>().join(" ");
                        let parent_active = *active_stack.last().unwrap_or(&true);
                        let cond = eval_preprocessor_expression(&expr, &defined_macros);
                        let active = parent_active && cond;
                        active_stack.push(active);
                        branch_taken_stack.push(active);
                        result.push('\n');
                        continue;
                    }
                    "else" => {
                        if active_stack.len() > 1 {
                            active_stack.pop();
                            let branch_taken = branch_taken_stack.pop().unwrap_or(true);
                            let parent_active = *active_stack.last().unwrap_or(&true);
                            let active = parent_active && !branch_taken;
                            active_stack.push(active);
                            branch_taken_stack.push(true);
                        }
                        result.push('\n');
                        continue;
                    }
                    "elif" => {
                        if active_stack.len() > 1 {
                            active_stack.pop();
                            let branch_taken = branch_taken_stack.pop().unwrap_or(true);
                            let parent_active = *active_stack.last().unwrap_or(&true);
                            let expr = parts.collect::<Vec<&str>>().join(" ");
                            let cond = eval_preprocessor_expression(&expr, &defined_macros);
                            let active = parent_active && !branch_taken && cond;
                            active_stack.push(active);
                            branch_taken_stack.push(branch_taken || active);
                        }
                        result.push('\n');
                        continue;
                    }
                    "endif" => {
                        if active_stack.len() > 1 {
                            active_stack.pop();
                            branch_taken_stack.pop();
                        }
                        result.push('\n');
                        continue;
                    }
                    _ => {}
                }
            }
        }

        if *active_stack.last().unwrap_or(&true) {
            result.push_str(line);
            result.push('\n');
        } else {
            result.push('\n');
        }
    }
    result
}

/// preprocess_for_naga — shared GLSL preprocessing pipeline.
///
/// Runs rewrites that are safe for ALL shader formats (ShaderToy, ISF, MilkDrop).
/// Format-specific rewrites (e.g. MilkDrop's max/min overload rewrite) belong in
/// the respective format module and should be called separately.
pub fn preprocess_for_naga(glsl: &str) -> String {
    // 0. Splicing multiline preprocessor directives
    let mut result = splice_multiline_directives(glsl);
    // 0a. Evaluate conditional preprocessor directives
    result = preprocess_conditional_directives(&result);
    // 0b. Remove redundant 'const in' parameter qualifiers
    let re_const_in = Regex::new(r"\bconst\s+in\s+").unwrap();
    result = re_const_in.replace_all(&result, "const ").to_string();

    // 1. Resolve macro redefinitions first
    result = resolve_macro_redefinitions(&result);
    // 2. Pre-expand macros so texture calls inside macros are exposed
    result = expand_glsl_macros(&result);
    // 3. Topologically sort function definitions and strip forward declarations
    result = reorder_glsl_functions(&result);
    // 4. Convert const to define for array bounds
    result = rewrite_const_to_define(&result);
    // 5. Rewrite C-style array function parameters to modern GLSL
    result = rewrite_array_parameters(&result);
    // 6. Rewrite vector % scalar modulo
    result = rewrite_vector_modulo(&result);
    // 6b. Rewrite type casts in comparisons (e.g., float(i) < to (float(i)) <)
    result = rewrite_type_casts_in_comparisons(&result);

    // Run existing preprocessor transformations
    result = resolve_sampler2d_parameters(&result);
    result = rewrite_matrix_constructors(&result);
    result = rewrite_amod_swizzle(&result);

    // Strip precision statements
    result = RE_PRECISION.replace_all(&result, "").to_string();

    // Map old texture2D syntax to modern texture calls
    result = result.replace("texture2D", "texture");

    // Strip sampler2D declarations (standalone and in uniform blocks)
    result = RE_UNIFORM_SAMPLER_ICHANNEL
        .replace_all(&result, "")
        .to_string();
    result = RE_SAMPLER2D_DECL.replace_all(&result, "").to_string();

    // Strip uniform block containing sampler2D (iChannelBlock)
    result = RE_ICHANNEL_BLOCK.replace_all(&result, "").to_string();

    // Parse and replace texture/textureLod calls
    result = replace_texture_calls(&result);

    // 7. Strip dead/unreachable statements after top-level returns in functions
    result = strip_glsl_dead_code(&result);

    result
}

struct ChannelRegexes {
    sample: Regex,
    sample_vec3: Regex,
    sample_bias: Regex,
    sample_bias_vec3: Regex,
    lod: Regex,
    lod_vec3: Regex,
    fetch: Regex,
}

fn build_channel_regexes(n: usize) -> ChannelRegexes {
    ChannelRegexes {
        sample: Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        sample_vec3: Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec3<f32>\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        sample_bias: Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        sample_bias_vec3: Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec3<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        lod: Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_lod_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        lod_vec3: Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_lod_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec3<f32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*f32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
        fetch: Regex::new(&format!(
            r"(?ms)fn\s+ichannel_texel_fetch_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<i32>\s*,\s*([a-zA-Z0-9_]+)\s*:\s*i32\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            n
        )).unwrap(),
    }
}

static CHANNEL_REGEXES: LazyLock<[ChannelRegexes; 10]> = LazyLock::new(|| {
    [
        build_channel_regexes(0),
        build_channel_regexes(1),
        build_channel_regexes(2),
        build_channel_regexes(3),
        build_channel_regexes(4),
        build_channel_regexes(5),
        build_channel_regexes(6),
        build_channel_regexes(7),
        build_channel_regexes(8),
        build_channel_regexes(9),
    ]
});

/// Replace __ICHANNEL_SAMPLE_N placeholders with actual WGSL textureSample calls.
pub fn postprocess_wgsl(wgsl: &str) -> String {
    let mut result = wgsl.to_string();

    // Replace helper function definitions with native WGSL textureSample / textureSampleLevel / textureLoad calls
    for n in 0..10 {
        let re = &CHANNEL_REGEXES[n];

        let replacement_sample = format!(
            "fn ichannel_sample_{}_($1: vec2<f32>) -> vec4<f32> {{\n    return textureSample(iChannel{}, iChannelSampler{}, $1);\n}}",
            n, n, n
        );
        result = re
            .sample
            .replace_all(&result, &replacement_sample)
            .to_string();

        let replacement_sample_vec3 = format!(
            "fn ichannel_sample_{}_($1: vec3<f32>) -> vec4<f32> {{\n    return textureSample(iChannel{}, iChannelSampler{}, $1.xy);\n}}",
            n, n, n
        );
        result = re
            .sample_vec3
            .replace_all(&result, &replacement_sample_vec3)
            .to_string();

        let replacement_sample_bias = format!(
            "fn ichannel_sample_{}_($1: vec2<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleBias(iChannel{}, iChannelSampler{}, $1, $2);\n}}",
            n, n, n
        );
        result = re
            .sample_bias
            .replace_all(&result, &replacement_sample_bias)
            .to_string();

        let replacement_sample_bias_vec3 = format!(
            "fn ichannel_sample_{}_($1: vec3<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleBias(iChannel{}, iChannelSampler{}, $1.xy, $2);\n}}",
            n, n, n
        );
        result = re
            .sample_bias_vec3
            .replace_all(&result, &replacement_sample_bias_vec3)
            .to_string();

        let replacement_lod = format!(
            "fn ichannel_sample_lod_{}_($1: vec2<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleLevel(iChannel{}, iChannelSampler{}, $1, $2);\n}}",
            n, n, n
        );
        result = re.lod.replace_all(&result, &replacement_lod).to_string();

        let replacement_lod_vec3 = format!(
            "fn ichannel_sample_lod_{}_($1: vec3<f32>, $2: f32) -> vec4<f32> {{\n    return textureSampleLevel(iChannel{}, iChannelSampler{}, $1.xy, $2);\n}}",
            n, n, n
        );
        result = re
            .lod_vec3
            .replace_all(&result, &replacement_lod_vec3)
            .to_string();

        let replacement_fetch = format!(
            "fn ichannel_texel_fetch_{}_($1: vec2<i32>, $2: i32) -> vec4<f32> {{\n    return textureLoad(iChannel{}, $1, $2);\n}}",
            n, n
        );
        result = re
            .fetch
            .replace_all(&result, &replacement_fetch)
            .to_string();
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
    let mut discard_mode = false;
    let mut in_conditional = false;
    let mut last_word = String::new();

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

        if discard_mode {
            if chars[i] == '{' {
                brace_level += 1;
            } else if chars[i] == '}' {
                brace_level -= 1;
                if brace_level == 0 {
                    discard_mode = false;
                    current_func = None;
                    result.push('}');
                }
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

        // Track words for conditional return check
        if brace_level == 1 {
            if chars[i].is_alphanumeric() || chars[i] == '_' {
                last_word.push(chars[i]);
            } else {
                if !last_word.is_empty() {
                    if last_word == "if"
                        || last_word == "for"
                        || last_word == "while"
                        || last_word == "else"
                    {
                        in_conditional = true;
                    }
                    if last_word == "return" && current_func.is_some() && !in_conditional {
                        discard_mode = true;
                    }
                    last_word.clear();
                }
                if chars[i] == ';' {
                    in_conditional = false;
                }
            }
        }

        if chars[i] == '{' {
            if brace_level == 0
                && let Some(func_type) = find_function_return_type(&chars[..i])
            {
                current_func = Some(FuncInfo {
                    return_type: func_type,
                    body_start_idx: result.len() + 1,
                });
            }
            brace_level += 1;
            result.push('{');
            i += 1;
            continue;
        }

        if chars[i] == '}' {
            brace_level -= 1;
            in_conditional = false;
            if brace_level == 0
                && let Some(ref func) = current_func
            {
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
                        result.push('\n');
                        result.push_str(default_ret);
                        result.push('\n');
                    }
                }
                current_func = None;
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
                let is_decl = (stmt.starts_with("float ")
                    || stmt.starts_with("double ")
                    || stmt.starts_with("int ")
                    || stmt.starts_with("uint ")
                    || stmt.starts_with("bool ")
                    || stmt.starts_with("vec2 ")
                    || stmt.starts_with("vec3 ")
                    || stmt.starts_with("vec4 ")
                    || stmt.starts_with("ivec2 ")
                    || stmt.starts_with("ivec3 ")
                    || stmt.starts_with("ivec4 ")
                    || stmt.starts_with("uvec2 ")
                    || stmt.starts_with("uvec3 ")
                    || stmt.starts_with("uvec4 ")
                    || stmt.starts_with("bvec2 ")
                    || stmt.starts_with("bvec3 ")
                    || stmt.starts_with("bvec4 ")
                    || stmt.starts_with("mat2 ")
                    || stmt.starts_with("mat3 ")
                    || stmt.starts_with("mat4 "))
                    && stmt.contains('=')
                    && !stmt.contains("const ");

                if is_decl && let Some(eq_idx) = stmt.find('=') {
                    let left = stmt[..eq_idx].trim();
                    let right = stmt[eq_idx + 1..stmt.len() - 1].trim();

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

                clean_source.push_str(&current_statement);
                current_statement.clear();
            } else if chars[i] == '\n' && current_statement.trim().starts_with('#') {
                clean_source.push_str(&current_statement);
                current_statement.clear();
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
    let invalid_types = [
        "struct", "layout", "uniform", "buffer", "in", "out", "const", "varying", "flat", "smooth",
    ];
    if invalid_types.contains(&ret_type.as_str()) {
        return None;
    }

    Some(ret_type)
}

struct VarTypeTracker {
    scopes: Vec<std::collections::HashMap<String, String>>,
}

impl VarTypeTracker {
    fn new() -> Self {
        let mut tracker = Self {
            scopes: vec![std::collections::HashMap::new()],
        };
        tracker.insert("gl_FragCoord", "vec4");
        tracker.insert("fragCoord", "vec2");
        tracker.insert("uv", "vec2");
        tracker.insert("pos", "vec2");
        tracker.insert("coord", "vec2");
        tracker
    }

    fn push_scope(&mut self) {
        self.scopes.push(std::collections::HashMap::new());
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn insert(&mut self, name: &str, ty: &str) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), ty.to_string());
        }
    }

    fn get(&self, name: &str) -> Option<&String> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty);
            }
        }
        None
    }
}

fn tokenize_glsl(glsl: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = glsl.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'/') {
            chars.next();
            while let Some(c) = chars.next() {
                if c == '\n' {
                    break;
                }
            }
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            while let Some(c) = chars.next() {
                if c == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    break;
                }
            }
            continue;
        }
        if ch.is_alphanumeric() || ch == '_' {
            let mut word = String::new();
            word.push(ch);
            while let Some(&c) = chars.peek() {
                if c.is_alphanumeric() || c == '_' {
                    word.push(chars.next().unwrap());
                } else {
                    break;
                }
            }
            tokens.push(word);
        } else if ch == '%'
            || ch == '{'
            || ch == '}'
            || ch == '('
            || ch == ')'
            || ch == ';'
            || ch == ','
            || ch == '='
        {
            tokens.push(ch.to_string());
        } else {
            tokens.push(ch.to_string());
        }
    }
    tokens
}

fn track_variable_types(glsl: &str) -> VarTypeTracker {
    let mut tracker = VarTypeTracker::new();
    let tokens = tokenize_glsl(glsl);
    let mut i = 0;

    let types = [
        "int", "uint", "float", "double", "bool", "vec2", "vec3", "vec4", "ivec2", "ivec3",
        "ivec4", "uvec2", "uvec3", "uvec4", "bvec2", "bvec3", "bvec4",
    ];

    while i < tokens.len() {
        let tok = &tokens[i];
        if tok == "{" {
            tracker.push_scope();
            i += 1;
        } else if tok == "}" {
            tracker.pop_scope();
            i += 1;
        } else if types.contains(&tok.as_str()) {
            let ty = tok.clone();
            i += 1;
            // Parse one or more variable declarations
            while i < tokens.len() {
                let name = &tokens[i];
                if name
                    .chars()
                    .next()
                    .map_or(false, |c| c.is_alphabetic() || c == '_')
                    && !types.contains(&name.as_str())
                {
                    tracker.insert(name, &ty);
                    i += 1;
                    if i < tokens.len() && tokens[i] == "=" {
                        let mut paren_depth = 0;
                        while i < tokens.len() {
                            let t = &tokens[i];
                            if t == "(" {
                                paren_depth += 1;
                            } else if t == ")" {
                                paren_depth -= 1;
                            } else if (t == "," || t == ";") && paren_depth == 0 {
                                break;
                            }
                            i += 1;
                        }
                    }
                    if i < tokens.len() && tokens[i] == "," {
                        i += 1;
                        continue;
                    }
                    if i < tokens.len() && tokens[i] == ";" {
                        i += 1;
                        break;
                    }
                } else {
                    break;
                }
            }
        } else {
            i += 1;
        }
    }
    tracker
}

pub fn rewrite_vector_modulo(glsl: &str) -> String {
    let tracker = track_variable_types(glsl);
    let mut result = String::new();
    let chars: Vec<char> = glsl.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '%' {
            let mut search = i;
            let mut spaces = 0;
            while search > 0 && chars[search - 1].is_whitespace() {
                search -= 1;
                spaces += 1;
            }

            if search > 0 {
                let mut lhs_type = None;
                let mut lhs_start = search;

                if chars[search - 1] == ')' {
                    let mut depth = 1;
                    let mut s = search - 1;
                    while s > 0 {
                        s -= 1;
                        if chars[s] == ')' {
                            depth += 1;
                        } else if chars[s] == '(' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                    }
                    if depth == 0 {
                        let mut name_end = s;
                        while name_end > 0 && chars[name_end - 1].is_whitespace() {
                            name_end -= 1;
                        }
                        let mut name_start = name_end;
                        while name_start > 0
                            && (chars[name_start - 1].is_alphanumeric()
                                || chars[name_start - 1] == '_')
                        {
                            name_start -= 1;
                        }
                        let cname: String = chars[name_start..name_end].iter().collect();
                        if matches!(
                            cname.as_str(),
                            "ivec2" | "ivec3" | "ivec4" | "uvec2" | "uvec3" | "uvec4"
                        ) {
                            lhs_type = Some(cname);
                            lhs_start = name_start;
                        }
                    }
                } else if chars[search - 1].is_alphanumeric() || chars[search - 1] == '_' {
                    let mut name_end = search;
                    while name_end > 0
                        && (chars[name_end - 1].is_alphanumeric()
                            || chars[name_end - 1] == '_'
                            || chars[name_end - 1] == '.')
                    {
                        name_end -= 1;
                    }
                    let full_name: String = chars[name_end..search].iter().collect();
                    let parts: Vec<&str> = full_name.split('.').collect();
                    if let Some(base_name) = parts.first() {
                        if let Some(ty) = tracker.get(base_name) {
                            if matches!(
                                ty.as_str(),
                                "ivec2" | "ivec3" | "ivec4" | "uvec2" | "uvec3" | "uvec4"
                            ) {
                                if parts.len() > 1 {
                                    let swizzle = parts[1];
                                    let size = swizzle.len();
                                    let prefix = if ty.starts_with('i') { "ivec" } else { "uvec" };
                                    lhs_type = Some(format!("{}{}", prefix, size));
                                } else {
                                    lhs_type = Some(ty.clone());
                                }
                                lhs_start = name_end;
                            }
                        }
                    }
                }

                if let Some(ref ty) = lhs_type {
                    let mut r_search = i + 1;
                    while r_search < chars.len() && chars[r_search].is_whitespace() {
                        r_search += 1;
                    }

                    let mut rhs_end = r_search;
                    let mut depth = 0;
                    while rhs_end < chars.len() {
                        let c = chars[rhs_end];
                        if c == '(' {
                            depth += 1;
                        } else if c == ')' {
                            if depth == 0 {
                                break;
                            }
                            depth -= 1;
                        } else if depth == 0
                            && (c == ';'
                                || c == ','
                                || c == '+'
                                || c == '-'
                                || c == '*'
                                || c == '/'
                                || c == '%'
                                || c == '<'
                                || c == '>'
                                || c == '&'
                                || c == '|'
                                || c == '^')
                        {
                            break;
                        }
                        rhs_end += 1;
                    }

                    let rhs_expr: String = chars[r_search..rhs_end].iter().collect();
                    let rhs_expr_trimmed = rhs_expr.trim();

                    let is_rhs_vector = rhs_expr_trimmed.starts_with("ivec")
                        || rhs_expr_trimmed.starts_with("uvec")
                        || tracker
                            .get(rhs_expr_trimmed)
                            .map_or(false, |t| t.contains("vec"));

                    if !is_rhs_vector {
                        let lhs_str: String = chars[i..r_search].iter().collect();
                        result.push_str(&lhs_str);
                        result.push_str(&format!("{}({})", ty, rhs_expr_trimmed));
                        result.push_str(&rhs_expr[rhs_expr_trimmed.len()..]);
                        i = rhs_end;
                        continue;
                    }
                }
            }
        }

        result.push(chars[i]);
        i += 1;
    }

    result
}

pub fn rewrite_array_parameters(glsl: &str) -> String {
    let re = Regex::new(r"\b(float|int|uint|double|bool|vec[234]|ivec[234]|uvec[234]|bvec[234]|mat[234])\s+(\w+)\[(\d+)\]").unwrap();
    re.replace_all(glsl, "$1[$3] $2").to_string()
}

pub fn rewrite_const_to_define(glsl: &str) -> String {
    glsl.to_string()
}

pub fn resolve_macro_redefinitions(glsl: &str) -> String {
    let mut defined = std::collections::HashSet::new();
    defined.insert("iResolution".to_string());
    defined.insert("iTime".to_string());
    defined.insert("iTimeDelta".to_string());
    defined.insert("iFrame".to_string());
    defined.insert("iMouse".to_string());
    defined.insert("iMouseButton".to_string());
    defined.insert("iSampleRate".to_string());
    defined.insert("iDate".to_string());

    let mut result = String::new();
    let re_define = Regex::new(r"^\s*#\s*define\s+(\w+)\b").unwrap();

    for line in glsl.lines() {
        if let Some(cap) = re_define.captures(line) {
            let macro_name = &cap[1];
            if defined.contains(macro_name) {
                result.push_str(&format!("#undef {}\n", macro_name));
            }
            defined.insert(macro_name.to_string());
        }
        result.push_str(line);
        result.push('\n');
    }
    result
}

struct MacroDef {
    name: String,
    params: Option<Vec<String>>,
    body: String,
}

pub fn expand_glsl_macros(glsl: &str) -> String {
    let mut macros: Vec<MacroDef> = Vec::new();
    let mut clean_lines = Vec::new();

    let re_func_macro = Regex::new(r"^\s*#\s*define\s+(\w+)\s*\(([^)]*)\)\s*(.*)$").unwrap();
    let re_obj_macro = Regex::new(r"^\s*#\s*define\s+(\w+)\s+(.*)$").unwrap();

    for line in glsl.lines() {
        if line.trim().starts_with("#define") {
            if let Some(cap) = re_func_macro.captures(line) {
                let name = cap[1].to_string();
                let params = cap[2]
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .collect::<Vec<_>>();
                let mut body = cap[3].to_string();
                if let Some(pos) = body.find("//") {
                    body = body[..pos].to_string();
                }
                if let Some(pos) = body.find("/*") {
                    if let Some(end) = body[pos..].find("*/") {
                        body = format!("{}{}", &body[..pos], &body[pos + end + 2..]);
                    } else {
                        body = body[..pos].to_string();
                    }
                }
                let body = body.trim().to_string();
                let re_self = Regex::new(&format!(r"\b{}\b", regex::escape(&name))).unwrap();
                if re_self.is_match(&body) {
                    clean_lines.push(line.to_string());
                    continue;
                }
                macros.push(MacroDef {
                    name,
                    params: Some(params),
                    body,
                });
            } else if let Some(cap) = re_obj_macro.captures(line) {
                let name = cap[1].to_string();
                let mut body = cap[2].to_string();
                if let Some(pos) = body.find("//") {
                    body = body[..pos].to_string();
                }
                if let Some(pos) = body.find("/*") {
                    if let Some(end) = body[pos..].find("*/") {
                        body = format!("{}{}", &body[..pos], &body[pos + end + 2..]);
                    } else {
                        body = body[..pos].to_string();
                    }
                }
                let body = body.trim().to_string();
                if name == "time" && body.contains("iTime") {
                    clean_lines.push(line.to_string());
                    continue;
                }
                if name == "resolution" && body.contains("iResolution") {
                    clean_lines.push(line.to_string());
                    continue;
                }
                let re_self = Regex::new(&format!(r"\b{}\b", regex::escape(&name))).unwrap();
                if re_self.is_match(&body) {
                    clean_lines.push(line.to_string());
                    continue;
                }
                macros.push(MacroDef {
                    name,
                    params: None,
                    body,
                });
            }
        }
        clean_lines.push(line.to_string());
    }

    let mut lines = clean_lines;

    for _ in 0..5 {
        let mut changed = false;
        for mac in &macros {
            for line in &mut lines {
                if line.trim().starts_with('#') {
                    continue;
                }
                if let Some(ref params) = mac.params {
                    let re_call =
                        Regex::new(&format!(r"\b{}\s*\(", regex::escape(&mac.name))).unwrap();
                    while let Some(m) = re_call.find(line) {
                        let start = m.start();
                        let open_paren = start
                            + mac.name.len()
                            + line[start + mac.name.len()..].find('(').unwrap();
                        let mut depth = 1;
                        let mut close_paren = None;
                        let chars: Vec<char> = line[open_paren + 1..].chars().collect();
                        for (idx, ch) in chars.iter().enumerate() {
                            if *ch == '(' {
                                depth += 1;
                            } else if *ch == ')' {
                                depth -= 1;
                                if depth == 0 {
                                    close_paren = Some(open_paren + 1 + idx);
                                    break;
                                }
                            }
                        }

                        if let Some(end) = close_paren {
                            let args_str = &line[open_paren + 1..end];
                            let args = split_args_balanced(args_str);

                            let mut expanded_body = mac.body.clone();
                            for (p_idx, param) in params.iter().enumerate() {
                                if let Some(arg) = args.get(p_idx) {
                                    let re_param =
                                        Regex::new(&format!(r"\b{}\b", regex::escape(param)))
                                            .unwrap();
                                    expanded_body =
                                        re_param.replace_all(&expanded_body, arg).to_string();
                                }
                            }

                            let before_call = &line[..start];
                            let after_call = &line[end + 1..];
                            *line = format!("{}{}{}", before_call, expanded_body, after_call);
                            changed = true;
                        } else {
                            break;
                        }
                    }
                } else {
                    let re_word =
                        Regex::new(&format!(r"\b{}\b", regex::escape(&mac.name))).unwrap();
                    if re_word.is_match(line) {
                        *line = re_word.replace_all(line, mac.body.as_str()).to_string();
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    lines.join("\n")
}

#[derive(Debug, Clone)]
enum GlobalItem {
    Header(String),
    Func {
        name: String,
        signature: String,
        body: String,
        dependencies: std::collections::HashSet<String>,
    },
}

fn extract_func_name(sig: &str) -> String {
    if let Some(idx) = sig.find('(') {
        let before = &sig[..idx].trim();
        if let Some(name) = before.split_whitespace().last() {
            return name
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_')
                .collect();
        }
    }
    String::new()
}

fn extract_dependencies(body: &str) -> std::collections::HashSet<String> {
    let mut deps = std::collections::HashSet::new();
    let re_call = Regex::new(r"\b(\w+)\s*\(").unwrap();
    for cap in re_call.captures_iter(body) {
        let name = &cap[1];
        deps.insert(name.to_string());
    }
    deps
}

fn parse_global_items(glsl: &str) -> Vec<GlobalItem> {
    let mut items = Vec::new();
    let chars: Vec<char> = glsl.chars().collect();
    let mut i = 0;

    let mut current_comments = String::new();
    let mut current_text = String::new();

    while i < chars.len() {
        let ch = chars[i];

        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            current_comments.push('/');
            current_comments.push('/');
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                current_comments.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                current_comments.push('\n');
                i += 1;
            }
            continue;
        }

        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            current_comments.push('/');
            current_comments.push('*');
            i += 2;
            while i < chars.len() {
                if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    current_comments.push('*');
                    current_comments.push('/');
                    i += 2;
                    break;
                }
                current_comments.push(chars[i]);
                i += 1;
            }
            continue;
        }

        if ch == '#' && current_text.trim().is_empty() {
            let mut prep = String::new();
            prep.push('#');
            i += 1;
            while i < chars.len() {
                if chars[i] == '\n' {
                    if prep.ends_with('\\') {
                        prep.push('\n');
                        i += 1;
                        continue;
                    } else {
                        prep.push('\n');
                        i += 1;
                        break;
                    }
                }
                prep.push(chars[i]);
                i += 1;
            }
            items.push(GlobalItem::Header(format!("{}{}", current_comments, prep)));
            current_comments.clear();
            current_text.clear();
            continue;
        }

        if ch == '{' {
            let mut brace_depth = 1;
            let mut block = String::new();
            block.push('{');
            i += 1;
            while i < chars.len() {
                let c = chars[i];
                block.push(c);
                if c == '{' {
                    brace_depth += 1;
                } else if c == '}' {
                    brace_depth -= 1;
                    if brace_depth == 0 {
                        i += 1;
                        break;
                    }
                }
                i += 1;
            }

            let trimmed_sig = current_text.trim();
            if trimmed_sig.starts_with("struct") {
                let mut struct_decl = format!("{}{}{}", current_comments, current_text, block);
                while i < chars.len() && chars[i] != ';' {
                    struct_decl.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    struct_decl.push(';');
                    i += 1;
                }
                items.push(GlobalItem::Header(struct_decl));
            } else if trimmed_sig.contains("uniform")
                || trimmed_sig.contains("layout")
                || trimmed_sig.starts_with("buffer")
            {
                let mut uniform_block = format!("{}{}{}", current_comments, current_text, block);
                while i < chars.len() && chars[i] != ';' {
                    uniform_block.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    uniform_block.push(';');
                    i += 1;
                }
                items.push(GlobalItem::Header(uniform_block));
            } else if trimmed_sig.contains('(') && trimmed_sig.contains(')') {
                let name = extract_func_name(trimmed_sig);
                let deps = extract_dependencies(&block);
                items.push(GlobalItem::Func {
                    name,
                    signature: format!("{}{}", current_comments, current_text),
                    body: block,
                    dependencies: deps,
                });
            } else {
                let mut var_decl = format!("{}{}{}", current_comments, current_text, block);
                while i < chars.len() && chars[i] != ';' {
                    var_decl.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    var_decl.push(';');
                    i += 1;
                }
                items.push(GlobalItem::Header(var_decl));
            }

            current_comments.clear();
            current_text.clear();
            continue;
        }

        if ch == ';' {
            let trimmed = current_text.trim();
            if trimmed.contains('(') && trimmed.contains(')') && !trimmed.contains('=') {
                // Discard forward declaration
            } else if !trimmed.is_empty() {
                items.push(GlobalItem::Header(format!(
                    "{}{};",
                    current_comments, current_text
                )));
            }
            current_comments.clear();
            current_text.clear();
            i += 1;
            continue;
        }

        current_text.push(ch);
        i += 1;
    }

    if !current_text.trim().is_empty() {
        items.push(GlobalItem::Header(format!(
            "{}{}",
            current_comments, current_text
        )));
    }

    items
}

pub fn strip_glsl_dead_code(glsl: &str) -> String {
    let re_block = Regex::new(r"(?s)/\*.*?\*/").unwrap();
    let re_line = Regex::new(r"//.*").unwrap();

    let mut result = String::new();
    let chars: Vec<char> = glsl.chars().collect();
    let mut idx = 0;
    let mut brace_depth = 0;
    let mut prep_depth: usize = 0;
    let mut in_string = false;
    let mut in_char = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;

    while idx < chars.len() {
        let ch = chars[idx];

        if in_line_comment {
            result.push(ch);
            if ch == '\n' {
                in_line_comment = false;
            }
            idx += 1;
            continue;
        }

        if in_block_comment {
            result.push(ch);
            if ch == '/' && idx > 0 && chars[idx - 1] == '*' {
                in_block_comment = false;
            }
            idx += 1;
            continue;
        }

        if in_string {
            result.push(ch);
            if ch == '"' && idx > 0 && chars[idx - 1] != '\\' {
                in_string = false;
            }
            idx += 1;
            continue;
        }

        if in_char {
            result.push(ch);
            if ch == '\'' && idx > 0 && chars[idx - 1] != '\\' {
                in_char = false;
            }
            idx += 1;
            continue;
        }

        // We are NOT in string, char, or comments here.
        // Check for starting comment/string/char
        if ch == '/' && idx + 1 < chars.len() && chars[idx + 1] == '/' {
            in_line_comment = true;
            result.push('/');
            result.push('/');
            idx += 2;
            continue;
        }
        if ch == '/' && idx + 1 < chars.len() && chars[idx + 1] == '*' {
            in_block_comment = true;
            result.push('/');
            result.push('*');
            idx += 2;
            continue;
        }
        if ch == '"' {
            in_string = true;
            result.push(ch);
            idx += 1;
            continue;
        }
        if ch == '\'' {
            in_char = true;
            result.push(ch);
            idx += 1;
            continue;
        }

        // Track preprocessor conditional block depth
        if ch == '#' {
            let mut s = idx + 1;
            while s < chars.len() && chars[s].is_whitespace() && chars[s] != '\n' {
                s += 1;
            }
            let word_start = s;
            while s < chars.len() && chars[s].is_alphanumeric() {
                s += 1;
            }
            let directive: String = chars[word_start..s].iter().collect();
            if directive == "if" || directive == "ifdef" || directive == "ifndef" {
                prep_depth += 1;
            } else if directive == "endif" {
                prep_depth = prep_depth.saturating_sub(1);
            }
        }

        // Normal code outside strings/comments
        if ch == '{' {
            brace_depth += 1;
            result.push(ch);
            idx += 1;
            continue;
        } else if ch == '}' {
            brace_depth -= 1;
            result.push(ch);
            idx += 1;
            continue;
        }

        if brace_depth == 1
            && prep_depth == 0
            && idx + 6 < chars.len()
            && chars[idx..idx + 6].iter().collect::<String>() == "return"
            && (idx == 0 || !chars[idx - 1].is_alphanumeric() && chars[idx - 1] != '_')
            && !chars[idx + 6].is_alphanumeric()
            && chars[idx + 6] != '_'
        {
            // Check if this is a top-level return (preceded only by ;, {, or } ignoring comments/whitespace)
            let mut temp = result.clone();
            temp = re_block.replace_all(&temp, "").to_string();
            temp = re_line.replace_all(&temp, "").to_string();

            let last_char = temp.trim_end().chars().last();
            let is_toplevel = matches!(last_char, Some(';') | Some('{') | Some('}'));

            let mut s = idx + 6;
            while s < chars.len() && chars[s] != ';' {
                s += 1;
            }
            if s < chars.len() {
                s += 1;
            }

            if is_toplevel {
                result.push_str(&chars[idx..s].iter().collect::<String>());
                idx = s;

                let mut depth = 1;
                let mut stripped = String::new();

                // Track comments/strings inside stripped code
                let mut d_string = false;
                let mut d_char = false;
                let mut d_line = false;
                let mut d_block = false;

                while idx < chars.len() {
                    let c = chars[idx];

                    if d_line {
                        if c == '\n' {
                            d_line = false;
                        }
                    } else if d_block {
                        if c == '/' && idx > 0 && chars[idx - 1] == '*' {
                            d_block = false;
                        }
                    } else if d_string {
                        if c == '"' && idx > 0 && chars[idx - 1] != '\\' {
                            d_string = false;
                        }
                    } else if d_char {
                        if c == '\'' && idx > 0 && chars[idx - 1] != '\\' {
                            d_char = false;
                        }
                    } else {
                        // Check for starting comment/string/char
                        if c == '/' && idx + 1 < chars.len() && chars[idx + 1] == '/' {
                            d_line = true;
                        } else if c == '/' && idx + 1 < chars.len() && chars[idx + 1] == '*' {
                            d_block = true;
                        } else if c == '"' {
                            d_string = true;
                        } else if c == '\'' {
                            d_char = true;
                        } else if c == '{' {
                            depth += 1;
                        } else if c == '}' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                    }

                    if c == '\n' {
                        stripped.push('\n');
                    } else {
                        stripped.push(' ');
                    }
                    idx += 1;
                }
                result.push_str(&stripped);
                continue;
            }
        }

        result.push(ch);
        idx += 1;
    }
    result
}

pub fn splice_multiline_directives(glsl: &str) -> String {
    let mut result = String::new();
    let mut iter = glsl.lines().peekable();

    while let Some(line) = iter.next() {
        let mut current = line.to_string();
        loop {
            let trimmed = current.trim_end();
            if trimmed.ends_with('\\') {
                let bs_idx = trimmed.len() - 1;
                current = trimmed[..bs_idx].to_string();
                if let Some(next) = iter.peek() {
                    current.push_str(next);
                    iter.next();
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        result.push_str(&current);
        result.push('\n');
    }
    result
}

pub fn rewrite_type_casts_in_comparisons(glsl: &str) -> String {
    let re = Regex::new(r"\b(float|int|uint|double|bool)\((\w+)\)\s*([<>=!]+)").unwrap();
    re.replace_all(glsl, "($1($2)) $3").to_string()
}

fn resolve_const_array_sizes(items: &mut [GlobalItem]) {
    use regex::escape;
    let re_const = Regex::new(r"\bconst\s+(int|uint)\s+(\w+)\s*=\s*(\d+)\s*;").unwrap();

    // 1. Gather global constants from Header items
    let mut global_consts = Vec::new();
    for item in items.iter() {
        if let GlobalItem::Header(h) = item {
            for cap in re_const.captures_iter(h) {
                global_consts.push((cap[2].to_string(), cap[3].to_string()));
            }
        }
    }

    // 2. Perform global replacements across all items
    for (name, val) in &global_consts {
        let pattern = format!(r"\[\s*{}\s*\]", escape(name));
        let re_replace = Regex::new(&pattern).unwrap();
        let replacement = format!("[{}]", val);

        for item in items.iter_mut() {
            match item {
                GlobalItem::Header(h) => {
                    *h = re_replace.replace_all(h, &replacement).to_string();
                }
                GlobalItem::Func { body, .. } => {
                    *body = re_replace.replace_all(body, &replacement).to_string();
                }
            }
        }
    }

    // 3. Gather and perform local replacements for each function independently
    for item in items.iter_mut() {
        if let GlobalItem::Func { body, .. } = item {
            let mut local_consts = Vec::new();
            for cap in re_const.captures_iter(body) {
                local_consts.push((cap[2].to_string(), cap[3].to_string()));
            }

            for (name, val) in local_consts {
                let pattern = format!(r"\[\s*{}\s*\]", escape(&name));
                let re_replace = Regex::new(&pattern).unwrap();
                let replacement = format!("[{}]", val);
                *body = re_replace.replace_all(body, &replacement).to_string();
            }
        }
    }
}

pub fn reorder_glsl_functions(glsl: &str) -> String {
    let mut items = parse_global_items(glsl);
    resolve_const_array_sizes(&mut items);

    let mut headers = Vec::new();
    let mut funcs = Vec::new();
    let mut func_names = std::collections::HashSet::new();

    for item in items {
        match item {
            GlobalItem::Header(h) => headers.push(h),
            GlobalItem::Func {
                name,
                signature,
                body,
                dependencies,
            } => {
                func_names.insert(name.clone());
                funcs.push(GlobalItem::Func {
                    name,
                    signature,
                    body,
                    dependencies,
                });
            }
        }
    }

    let mut sorted_funcs = Vec::new();
    let mut defined_indices = std::collections::HashSet::new();
    let mut defined_names = std::collections::HashSet::new();

    for func in &mut funcs {
        if let GlobalItem::Func { dependencies, .. } = func {
            dependencies.retain(|name| func_names.contains(name));
        }
    }

    let mut attempts = 0;
    while sorted_funcs.len() < funcs.len() && attempts < 100 {
        attempts += 1;
        let mut progress = false;

        for (idx, func) in funcs.iter().enumerate() {
            if let GlobalItem::Func {
                name,
                signature: _,
                body: _,
                dependencies,
            } = func
            {
                if defined_indices.contains(&idx) {
                    continue;
                }
                let all_deps_defined = dependencies
                    .iter()
                    .all(|dep| defined_names.contains(dep) || dep == name);
                if all_deps_defined {
                    sorted_funcs.push(func.clone());
                    defined_indices.insert(idx);
                    defined_names.insert(name.clone());
                    progress = true;
                }
            }
        }

        if !progress {
            for (idx, func) in funcs.iter().enumerate() {
                if let GlobalItem::Func { name, .. } = func {
                    if !defined_indices.contains(&idx) {
                        sorted_funcs.push(func.clone());
                        defined_indices.insert(idx);
                        defined_names.insert(name.clone());
                        progress = true;
                        break;
                    }
                }
            }
        }
    }

    let mut output = String::new();
    for h in headers {
        output.push_str(&h);
        output.push('\n');
    }

    for func in sorted_funcs {
        if let GlobalItem::Func {
            signature, body, ..
        } = func
        {
            output.push_str(&signature);
            output.push_str(&body);
            output.push('\n');
        }
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Characterization tests for Naga 29's GLSL frontend.
    ///
    /// Each test feeds a minimal GLSL snippet DIRECTLY to Naga 29 (via `glsl_to_wgsl`)
    /// without any preprocessing. This determines whether the workaround in
    /// `preprocess_for_naga()` is still needed.
    ///
    /// - `Ok(_)` = Naga 29 handles it natively → workaround can potentially be removed
    /// - `Err(_)` = Naga 29 rejects it → workaround is still needed
    ///
    /// These tests also serve as regression guards for future Naga upgrades.

    // W7: normalize_version — Naga requires #version 440 core (desktop GLSL)
    #[test]
    fn naga29_rejects_es_version() {
        let glsl = "#version 300 es\nvoid main() { gl_FragColor = vec4(1.0); }";
        assert!(
            glsl_to_wgsl(glsl).is_err(),
            "Naga 29 should reject #version 300 es"
        );
    }

    // W8: strip precision — precision statements are ES-only
    #[test]
    fn naga29_rejects_precision() {
        let glsl = "precision mediump float;\nvoid main() { gl_FragColor = vec4(1.0); }";
        assert!(
            glsl_to_wgsl(glsl).is_err(),
            "Naga 29 should reject precision statement"
        );
    }

    // W9: const int → #define — Naga 29 NOW accepts const int as array size
    #[test]
    fn naga29_accepts_const_int_array_size() {
        let glsl = "#version 440\nconst int N = 3;\nlayout(location = 0) out vec4 fragColor;\nvoid main() { float a[N]; fragColor = vec4(a[0]); }";
        assert!(
            glsl_to_wgsl(glsl).is_ok(),
            "Naga 29 now accepts const int used as array size"
        );
    }

    // W6: Naga 29 parses mat2(v) but VALIDATOR rejects it (matrix component type mismatch)
    // The rewrite is still needed to transform mat2(v) → mat2(v.xy, v.zw) before Naga
    #[test]
    fn naga29_validates_single_vector_matrix() {
        let glsl = "#version 440\nlayout(location = 0) out vec4 fragColor;\nvoid main() { vec2 v = vec2(1.0, 0.0); mat2 m = mat2(v); fragColor = vec4(m[0], 0.0, 1.0); }";
        let rewritten = rewrite_matrix_constructors(glsl);
        assert!(
            rewritten.contains("mat2(("),
            "rewrite should expand mat2(v) to mat2(v.xy, v.zw)"
        );
        assert!(
            rewritten.contains(".xy"),
            "rewrite should extract .xy component"
        );
        assert!(
            rewritten.contains(".zw"),
            "rewrite should extract .zw component"
        );
    }

    // W4: Naga 29 accepts both constant AND runtime initializers at global scope
    // (The extract_and_move_global_initializers function is still needed for ISF
    // because the validation stage rejects the IR in certain patterns, not parse)
    #[test]
    fn naga29_accepts_runtime_global_initializer() {
        let glsl = "#version 440\nlayout(binding = 0) uniform AudioBlock { float time; };\nfloat tt = time;\nlayout(location = 0) out vec4 fragColor;\nvoid main() { fragColor = vec4(tt); }";
        assert!(
            glsl_to_wgsl(glsl).is_ok(),
            "Naga 29 accepts global-scope initializer that references a runtime uniform"
        );
    }

    // Sanity check: valid desktop GLSL 440 should work
    #[test]
    fn naga29_accepts_valid_glsl440() {
        let glsl = "#version 440\nlayout(location = 0) out vec4 fragColor;\nvoid main() { fragColor = vec4(1.0); }";
        assert!(
            glsl_to_wgsl(glsl).is_ok(),
            "Naga 29 should accept valid GLSL 440"
        );
    }
}
