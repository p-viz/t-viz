use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};

static G_MEGABUF: OnceLock<Mutex<HashMap<usize, f64>>> = OnceLock::new();

// ── Static regexes (compiled once per process lifetime) ──

static RE_HEX: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)\$x([0-9a-f]+)")
        .expect("RE_HEX: valid hex buffer reference pattern")
});

static RE_CHAR: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"\$'([^'])'")
        .expect("RE_CHAR: valid char literal pattern")
});

// Matches a local `sampler sampler_worms;` declaration line in translated HLSL→GLSL.
// project-m precedent: strip the declaration since the sampler is provided as an
// alias for sampler_noise_lq via the GLSL preamble.
static RE_SAMPLER_WORMS_DECL: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"^\s*sampler\s+sampler_worms\s*;\s*\n?")
        .expect("RE_SAMPLER_WORMS_DECL: matches local sampler_worms declaration line")
});

pub fn get_gmegabuf() -> &'static Mutex<HashMap<usize, f64>> {
    G_MEGABUF.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn find_matching_paren(s: &str, open_idx: usize, open_char: u8, close_char: u8) -> Option<usize> {
    let mut level = 0;
    for (idx, b) in s.as_bytes().iter().enumerate().skip(open_idx) {
        if *b == open_char {
            level += 1;
        } else if *b == close_char {
            level -= 1;
            if level == 0 {
                return Some(idx);
            }
        }
    }
    None
}

pub fn find_rhs_end(s: &str, start_idx: usize) -> usize {
    let mut level = 0;
    let bytes = s.as_bytes();
    for idx in start_idx..s.len() {
        let b = bytes[idx];
        if b == b'(' || b == b'[' {
            level += 1;
        } else if b == b')' || b == b']' {
            level -= 1;
            if level < 0 {
                return idx;
            }
        } else if level == 0 {
            if b == b';' || b == b',' {
                return idx;
            }
        }
    }
    s.len()
}

pub fn find_base_start(s: &str, bracket_idx: usize) -> usize {
    let mut idx = bracket_idx;
    let bytes = s.as_bytes();

    // skip whitespace backwards
    while idx > 0 && bytes[idx - 1].is_ascii_whitespace() {
        idx -= 1;
    }

    let mut paren_level = 0;
    let mut bracket_level = 0;

    while idx > 0 {
        let b = bytes[idx - 1];
        if b == b')' {
            paren_level += 1;
        } else if b == b'(' {
            paren_level -= 1;
            if paren_level < 0 {
                break;
            }
        } else if b == b']' {
            bracket_level += 1;
        } else if b == b'[' {
            bracket_level -= 1;
            if bracket_level < 0 {
                break;
            }
        } else if paren_level == 0 && bracket_level == 0 {
            if matches!(b, b';' | b',' | b'=' | b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'|' | b'&' | b'<' | b'>' | b'!') {
                break;
            }
        }
        idx -= 1;
    }

    idx
}

pub fn rewrite_buffer_expressions(eq: &str) -> String {
    let mut s = eq.to_string();

    s = RE_HEX.replace_all(&s, |caps: &regex::Captures| {
        let hex_str = &caps[1];
        if let Ok(val) = u64::from_str_radix(hex_str, 16) {
            format!("{}.0", val)
        } else {
            "0.0".to_string()
        }
    }).to_string();

    s = RE_CHAR.replace_all(&s, |caps: &regex::Captures| {
        let c_str = &caps[1];
        if let Some(c) = c_str.chars().next() {
            format!("{}.0", c as u32)
        } else {
            "0.0".to_string()
        }
    }).to_string();

    s = s.replace("$PI", "3.141592653589793")
         .replace("$pi", "3.141592653589793")
         .replace("$E", "2.71828183")
         .replace("$e", "2.71828183")
         .replace("$PHI", "1.61803399")
         .replace("$phi", "1.61803399");

    let mut i = 0;
    while i < s.len() {
        let lower = s[i..].to_lowercase();

        if lower.starts_with("gmegabuf") || lower.starts_with("megabuf") {
            let is_global = lower.starts_with("gmegabuf");
            let keyword_len = if is_global { 8 } else { 7 };

            let is_word = if i > 0 {
                let prev = s.as_bytes()[i - 1];
                !(prev.is_ascii_alphanumeric() || prev == b'_')
            } else {
                true
            };

            if is_word {
                let mut open_paren_idx = i + keyword_len;
                while open_paren_idx < s.len() && s.as_bytes()[open_paren_idx].is_ascii_whitespace() {
                    open_paren_idx += 1;
                }

                if open_paren_idx < s.len() && s.as_bytes()[open_paren_idx] == b'(' {
                    if let Some(close_paren_idx) = find_matching_paren(&s, open_paren_idx, b'(', b')') {
                        let idx_expr = s[open_paren_idx + 1..close_paren_idx].trim().to_string();

                        let mut next_idx = close_paren_idx + 1;
                        while next_idx < s.len() && s.as_bytes()[next_idx].is_ascii_whitespace() {
                            next_idx += 1;
                        }

                        if next_idx < s.len() && s.as_bytes()[next_idx] == b'=' && (next_idx + 1 >= s.len() || s.as_bytes()[next_idx + 1] != b'=') {
                            let rhs_start = next_idx + 1;
                            let rhs_end = find_rhs_end(&s, rhs_start);
                            let rhs_expr = s[rhs_start..rhs_end].trim().to_string();

                            let replacement = if is_global {
                                format!("assign_gmegabuf({}, {})", idx_expr, rhs_expr)
                            } else {
                                format!("assign_megabuf({}, {})", idx_expr, rhs_expr)
                            };

                            s.replace_range(i..rhs_end, &replacement);
                            continue;
                        } else {
                            let replacement = if is_global {
                                format!("read_gmegabuf({})", idx_expr)
                            } else {
                                format!("read_megabuf({})", idx_expr)
                            };
                            s.replace_range(i..close_paren_idx + 1, &replacement);
                            continue;
                        }
                    }
                }
            }
        }

        if s.as_bytes()[i] == b'[' {
            if let Some(close_bracket_idx) = find_matching_paren(&s, i, b'[', b']') {
                let idx_expr = s[i + 1..close_bracket_idx].trim().to_string();

                let base_start = find_base_start(&s, i);
                let base_expr = s[base_start..i].trim().to_string();

                if !base_expr.is_empty() {
                    let mut next_idx = close_bracket_idx + 1;
                    while next_idx < s.len() && s.as_bytes()[next_idx].is_ascii_whitespace() {
                        next_idx += 1;
                    }

                    let is_assign = next_idx < s.len() && s.as_bytes()[next_idx] == b'=' && (next_idx + 1 >= s.len() || s.as_bytes()[next_idx + 1] != b'=');
                    let end_idx = if is_assign {
                        find_rhs_end(&s, next_idx + 1)
                    } else {
                        close_bracket_idx + 1
                    };

                    let is_global = base_expr.to_lowercase() == "gmem";

                    let replacement = if is_assign {
                        let rhs_expr = s[next_idx + 1..end_idx].trim().to_string();
                        if is_global {
                            format!("assign_gmegabuf({}, {})", idx_expr, rhs_expr)
                        } else if idx_expr.is_empty() {
                            format!("assign_megabuf({}, {})", base_expr, rhs_expr)
                        } else {
                            format!("assign_megabuf(({}) + ({}), {})", base_expr, idx_expr, rhs_expr)
                        }
                    } else {
                        if is_global {
                            format!("read_gmegabuf({})", idx_expr)
                        } else if idx_expr.is_empty() {
                            format!("read_megabuf({})", base_expr)
                        } else {
                            format!("read_megabuf(({}) + ({}))", base_expr, idx_expr)
                        }
                    };

                    s.replace_range(base_start..end_idx, &replacement);
                    i = base_start;
                    continue;
                }
            }
        }

        if s.as_bytes()[i] == b'%' {
            let base_start = find_base_start(&s, i);
            let base_expr_raw = &s[base_start..i];
            let trimmed_base_len = base_expr_raw.trim_start().len();
            let actual_base_start = base_start + (base_expr_raw.len() - trimmed_base_len);
            let base_expr = base_expr_raw.trim().to_string();

            let rhs_start = i + 1;
            let rhs_end = find_rhs_end(&s, rhs_start);
            let rhs_expr_raw = &s[rhs_start..rhs_end];
            let trimmed_rhs_len = rhs_expr_raw.trim_end().len();
            let actual_rhs_end = rhs_start + trimmed_rhs_len;
            let rhs_expr = rhs_expr_raw.trim().to_string();

            if !base_expr.is_empty() && !rhs_expr.is_empty() {
                let replacement = format!("mod({}, {})", base_expr, rhs_expr);
                s.replace_range(actual_base_start..actual_rhs_end, &replacement);
                i = actual_base_start;
                continue;
            }
        }

        i += 1;
    }
    s
}

/// Strip local `sampler sampler_worms;` declarations from generated GLSL so
/// naga does not see an unknown sampler name. The GLSL preamble aliases
/// `sampler_worms` to `sampler_noise_lq`, so any references to it remain
/// valid after stripping the declaration.
pub fn strip_sampler_worms_declarations(input: &str) -> String {
    RE_SAMPLER_WORMS_DECL.replace_all(input, "").to_string()
}
