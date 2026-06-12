use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static G_MEGABUF: OnceLock<Mutex<HashMap<usize, f64>>> = OnceLock::new();

pub fn get_gmegabuf() -> &'static Mutex<HashMap<usize, f64>> {
    G_MEGABUF.get_or_init(|| Mutex::new(HashMap::new()))
}

// ── Tokenizer Structures & Logic ──

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Whitespace(String),
    Comment(String),
    Preprocessor(String),
    Identifier(String),
    Number(String),
    StringLiteral(String),
    Punctuation(String),
}

pub fn tokenize(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        // Preprocessor directive (starts with # at beginning of line or line start)
        let is_at_line_start = if i == 0 {
            true
        } else {
            let mut j = i;
            let mut only_ws = true;
            while j > 0 {
                j -= 1;
                if chars[j] == '\n' {
                    break;
                }
                if !chars[j].is_whitespace() {
                    only_ws = false;
                    break;
                }
            }
            only_ws
        };

        if chars[i] == '#' && is_at_line_start {
            let mut prep = String::new();
            while i < chars.len() {
                let c = chars[i];
                prep.push(c);
                i += 1;
                if c == '\n' {
                    break;
                }
            }
            tokens.push(Token::Preprocessor(prep));
            continue;
        }

        // Line comment
        if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '/' {
            let mut comment = String::new();
            while i < chars.len() {
                let c = chars[i];
                comment.push(c);
                i += 1;
                if c == '\n' {
                    break;
                }
            }
            tokens.push(Token::Comment(comment));
            continue;
        }

        // Block comment
        if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '*' {
            let mut comment = String::new();
            comment.push_str("/*");
            i += 2;
            while i < chars.len() {
                if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '/' {
                    comment.push_str("*/");
                    i += 2;
                    break;
                }
                comment.push(chars[i]);
                i += 1;
            }
            tokens.push(Token::Comment(comment));
            continue;
        }

        // Whitespace
        if chars[i].is_whitespace() {
            let mut ws = String::new();
            while i < chars.len() && chars[i].is_whitespace() {
                ws.push(chars[i]);
                i += 1;
            }
            tokens.push(Token::Whitespace(ws));
            continue;
        }

        // Identifier
        if chars[i].is_ascii_alphabetic() || chars[i] == '_' {
            let mut ident = String::new();
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                ident.push(chars[i]);
                i += 1;
            }
            tokens.push(Token::Identifier(ident));
            continue;
        }

        // Number
        let is_num_start = chars[i].is_ascii_digit()
            || (chars[i] == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit());
        if is_num_start {
            let mut num = String::new();
            let mut has_dot = false;
            let mut has_exp = false;
            if chars[i] == '.' {
                has_dot = true;
                num.push('.');
                i += 1;
            }
            while i < chars.len() {
                let c = chars[i];
                if c.is_ascii_digit() {
                    num.push(c);
                } else if c == '.' && !has_dot && !has_exp {
                    has_dot = true;
                    num.push(c);
                } else if (c == 'e' || c == 'E') && !has_exp {
                    has_exp = true;
                    num.push(c);
                    if i + 1 < chars.len() && (chars[i + 1] == '+' || chars[i + 1] == '-') {
                        num.push(chars[i + 1]);
                        i += 1;
                    }
                } else {
                    break;
                }
                i += 1;
            }
            tokens.push(Token::Number(num));
            continue;
        }

        // String literal
        if chars[i] == '"' || chars[i] == '\'' {
            let quote = chars[i];
            let mut s = String::new();
            s.push(quote);
            i += 1;
            let mut escaped = false;
            while i < chars.len() {
                let c = chars[i];
                s.push(c);
                i += 1;
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == quote {
                    break;
                }
            }
            tokens.push(Token::StringLiteral(s));
            continue;
        }

        // Punctuation & Operators
        let mut p = String::new();
        p.push(chars[i]);
        i += 1;
        if i < chars.len() {
            let next = chars[i];
            let first = p.chars().next().unwrap();
            let combined = match (first, next) {
                ('+', '=')
                | ('-', '=')
                | ('*', '=')
                | ('/', '=')
                | ('%', '=')
                | ('=', '=')
                | ('!', '=')
                | ('<', '=')
                | ('>', '=')
                | ('&', '&')
                | ('|', '|')
                | ('<', '<')
                | ('>', '>') => true,
                _ => false,
            };
            if combined {
                p.push(next);
                i += 1;
            }
        }
        tokens.push(Token::Punctuation(p));
    }

    tokens
}

pub fn tokens_to_string(tokens: &[Token]) -> String {
    let mut s = String::new();
    for t in tokens {
        match t {
            Token::Whitespace(val) => s.push_str(val),
            Token::Comment(val) => s.push_str(val),
            Token::Preprocessor(val) => s.push_str(val),
            Token::Identifier(val) => s.push_str(val),
            Token::Number(val) => s.push_str(val),
            Token::StringLiteral(val) => s.push_str(val),
            Token::Punctuation(val) => s.push_str(val),
        }
    }
    s
}

// ── Token Processors ──

pub fn promote_integers(tokens: &mut [Token]) {
    for t in tokens {
        if let Token::Number(val) = t {
            if !val.contains('.') && !val.contains('e') && !val.contains('E') {
                *val = format!("{}.0", val);
            }
        }
    }
}

pub fn map_identifiers(tokens: &mut [Token]) {
    for t in tokens {
        if let Token::Identifier(val) = t {
            match val.as_str() {
                "fragColor" => *val = "local_fragColor".to_string(),
                "lerp" => *val = "hlsl_lerp".to_string(),
                "frac" => *val = "fract".to_string(),
                "atan2" => *val = "atan".to_string(),
                "ddx" => *val = "dFdx".to_string(),
                "ddy" => *val = "dFdy".to_string(),
                "pow" => *val = "hlsl_pow".to_string(),
                "float1" => *val = "float".to_string(),
                "float2" => *val = "vec2".to_string(),
                "float3" => *val = "vec3".to_string(),
                "float4" => *val = "vec4".to_string(),
                "float2x2" => *val = "mat2".to_string(),
                "float3x3" => *val = "mat3".to_string(),
                "float4x4" => *val = "mat4".to_string(),
                "shader_body" => *val = "void main()".to_string(),
                _other => {}
            }
        }
    }
}

pub fn comment_out_samplers(tokens: &mut Vec<Token>) {
    let mut i = 0;
    while i < tokens.len() {
        if let Token::Identifier(ref ty) = tokens[i] {
            if ty == "sampler" || ty == "sampler2D" || ty == "sampler3D" {
                // Check if this sampler is part of a global uniform declaration (preceded by 'uniform' or 'layout')
                let mut prev = i;
                let mut is_uniform = false;
                while prev > 0 {
                    prev -= 1;
                    match &tokens[prev] {
                        Token::Whitespace(_) | Token::Comment(_) => continue,
                        Token::Identifier(name) if name == "uniform" || name == "layout" => {
                            is_uniform = true;
                            break;
                        }
                        _ => break,
                    }
                }

                if !is_uniform {
                    let mut j = i + 1;
                    while j < tokens.len()
                        && (matches!(tokens[j], Token::Whitespace(_))
                            || matches!(tokens[j], Token::Comment(_)))
                    {
                        j += 1;
                    }
                    if j < tokens.len() {
                        if let Token::Identifier(_) = tokens[j] {
                            let mut k = j + 1;
                            while k < tokens.len()
                                && (matches!(tokens[k], Token::Whitespace(_))
                                    || matches!(tokens[k], Token::Comment(_)))
                            {
                                k += 1;
                            }
                            if k < tokens.len()
                                && matches!(tokens[k], Token::Punctuation(ref p) if p == ";")
                            {
                                let span_str = tokens_to_string(&tokens[i..=k]);
                                let commented = format!("// {}", span_str.replace('\n', "\n// "));
                                tokens.splice(i..=k, vec![Token::Comment(commented)]);
                                continue;
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
}

pub fn process_mul_calls(tokens: &mut Vec<Token>) {
    let mut i = 0;
    while i < tokens.len() {
        if let Token::Identifier(ref name) = tokens[i] {
            if name == "mul" {
                let mut open_idx = i + 1;
                while open_idx < tokens.len() && matches!(tokens[open_idx], Token::Whitespace(_)) {
                    open_idx += 1;
                }
                if open_idx < tokens.len()
                    && matches!(tokens[open_idx], Token::Punctuation(ref p) if p == "(")
                {
                    let mut depth = 1;
                    let mut comma_idx = None;
                    let mut close_idx = None;
                    for k in (open_idx + 1)..tokens.len() {
                        match tokens[k] {
                            Token::Punctuation(ref p) if p == "(" => depth += 1,
                            Token::Punctuation(ref p) if p == ")" => {
                                depth -= 1;
                                if depth == 0 {
                                    close_idx = Some(k);
                                    break;
                                }
                            }
                            Token::Punctuation(ref p) if p == "," && depth == 1 => {
                                comma_idx = Some(k);
                            }
                            _ => {}
                        }
                    }
                    if let (Some(comma), Some(close)) = (comma_idx, close_idx) {
                        let mut arg1 = tokens[open_idx + 1..comma].to_vec();
                        let mut arg2 = tokens[comma + 1..close].to_vec();
                        process_mul_calls(&mut arg1);
                        process_mul_calls(&mut arg2);

                        let mut replacement = vec![
                            Token::Punctuation("(".to_string()),
                            Token::Punctuation("(".to_string()),
                        ];
                        replacement.extend(arg1);
                        replacement.push(Token::Punctuation(")".to_string()));
                        replacement.push(Token::Punctuation("*".to_string()));
                        replacement.push(Token::Punctuation("(".to_string()));
                        replacement.extend(arg2);
                        replacement.push(Token::Punctuation(")".to_string()));
                        replacement.push(Token::Punctuation(")".to_string()));

                        tokens.splice(i..=close, replacement);
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
}

pub fn process_comma_vectors(tokens: &mut Vec<Token>) {
    let mut i = 0;
    while i < tokens.len() {
        if matches!(tokens[i], Token::Punctuation(ref p) if p == "(") {
            let mut is_fn_call = false;
            let mut prev = i;
            while prev > 0 {
                prev -= 1;
                match tokens[prev] {
                    Token::Whitespace(_) | Token::Comment(_) => continue,
                    Token::Identifier(_) => {
                        is_fn_call = true;
                        break;
                    }
                    _ => break,
                }
            }

            if !is_fn_call {
                let mut depth = 1;
                let mut inner_tokens = Vec::new();
                let mut close_idx = None;
                for k in (i + 1)..tokens.len() {
                    match tokens[k] {
                        Token::Punctuation(ref p) if p == "(" => depth += 1,
                        Token::Punctuation(ref p) if p == ")" => {
                            depth -= 1;
                            if depth == 0 {
                                close_idx = Some(k);
                                break;
                            }
                        }
                        _ => {}
                    }
                    inner_tokens.push(tokens[k].clone());
                }

                if let Some(close) = close_idx {
                    let mut args = Vec::new();
                    let mut current_arg = Vec::new();
                    let mut inner_depth = 0;
                    for t in inner_tokens {
                        match t {
                            Token::Punctuation(ref p) if p == "(" => {
                                inner_depth += 1;
                                current_arg.push(t);
                            }
                            Token::Punctuation(ref p) if p == ")" => {
                                inner_depth -= 1;
                                current_arg.push(t);
                            }
                            Token::Punctuation(ref p) if p == "," && inner_depth == 0 => {
                                args.push(current_arg);
                                current_arg = Vec::new();
                            }
                            _ => current_arg.push(t),
                        }
                    }
                    args.push(current_arg);

                    let args: Vec<Vec<Token>> = args
                        .into_iter()
                        .map(|arg| {
                            let mut a = arg;
                            while a
                                .first()
                                .map_or(false, |t| matches!(t, Token::Whitespace(_)))
                            {
                                a.remove(0);
                            }
                            while a
                                .last()
                                .map_or(false, |t| matches!(t, Token::Whitespace(_)))
                            {
                                a.pop();
                            }
                            a
                        })
                        .collect();

                    fn is_simple_expr(t_list: &[Token]) -> bool {
                        if t_list.is_empty() {
                            return false;
                        }
                        if t_list.len() == 1 {
                            return matches!(t_list[0], Token::Identifier(_) | Token::Number(_));
                        }
                        if t_list.len() == 2 {
                            return matches!(t_list[0], Token::Punctuation(ref p) if p == "-" || p == "+")
                                && matches!(t_list[1], Token::Identifier(_) | Token::Number(_));
                        }
                        false
                    }

                    if args.len() == 2 && is_simple_expr(&args[0]) && is_simple_expr(&args[1]) {
                        let mut replacement = vec![
                            Token::Identifier("vec2".to_string()),
                            Token::Punctuation("(".to_string()),
                        ];
                        replacement.extend(args[0].clone());
                        replacement.push(Token::Punctuation(",".to_string()));
                        replacement.extend(args[1].clone());
                        replacement.push(Token::Punctuation(")".to_string()));
                        tokens.splice(i..=close, replacement);
                        continue;
                    } else if args.len() == 3
                        && is_simple_expr(&args[0])
                        && is_simple_expr(&args[1])
                        && is_simple_expr(&args[2])
                    {
                        let mut replacement = vec![
                            Token::Identifier("vec3".to_string()),
                            Token::Punctuation("(".to_string()),
                        ];
                        replacement.extend(args[0].clone());
                        replacement.push(Token::Punctuation(",".to_string()));
                        replacement.extend(args[1].clone());
                        replacement.push(Token::Punctuation(",".to_string()));
                        replacement.extend(args[2].clone());
                        replacement.push(Token::Punctuation(")".to_string()));
                        tokens.splice(i..=close, replacement);
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
}

pub fn process_rand_frame(tokens: &mut Vec<Token>) {
    let mut i = 0;
    while i < tokens.len() {
        if let Token::Identifier(ref name) = tokens[i] {
            if name == "rand_frame" {
                let mut next_idx = i + 1;
                while next_idx < tokens.len()
                    && (matches!(tokens[next_idx], Token::Whitespace(_))
                        || matches!(tokens[next_idx], Token::Comment(_)))
                {
                    next_idx += 1;
                }
                let has_dot = if next_idx < tokens.len() {
                    matches!(tokens[next_idx], Token::Punctuation(ref p) if p == ".")
                } else {
                    false
                };
                if !has_dot {
                    tokens.insert(i + 1, Token::Punctuation(".".to_string()));
                    tokens.insert(i + 2, Token::Identifier("x".to_string()));
                    i += 2;
                }
            }
        }
        i += 1;
    }
}

pub fn process_assignments(tokens: &mut Vec<Token>) {
    let mut i = 0;
    while i < tokens.len() {
        if let Token::Identifier(ref name) = tokens[i] {
            if name == "mus" || name == "base" || name == "v" {
                let is_vec3 = name == "mus" || name == "base";
                let mut eq_idx = i + 1;
                while eq_idx < tokens.len() && matches!(tokens[eq_idx], Token::Whitespace(_)) {
                    eq_idx += 1;
                }
                if eq_idx < tokens.len()
                    && matches!(tokens[eq_idx], Token::Punctuation(ref p) if p == "=")
                {
                    let mut semi_idx = None;
                    let mut depth = 0;
                    for k in (eq_idx + 1)..tokens.len() {
                        match tokens[k] {
                            Token::Punctuation(ref p) if p == "(" => depth += 1,
                            Token::Punctuation(ref p) if p == ")" => {
                                if depth > 0 {
                                    depth -= 1;
                                }
                            }
                            Token::Punctuation(ref p) if p == ";" && depth == 0 => {
                                semi_idx = Some(k);
                                break;
                            }
                            _ => {}
                        }
                    }
                    if let Some(semi) = semi_idx {
                        let expr_tokens = tokens[eq_idx + 1..semi].to_vec();
                        let expr_str = tokens_to_string(&expr_tokens).trim().to_string();
                        let expected_prefix = if is_vec3 { "vec3" } else { "vec2" };
                        if !expr_str.starts_with(expected_prefix) {
                            let mut replacement = vec![
                                Token::Punctuation("=".to_string()),
                                Token::Whitespace(" ".to_string()),
                                Token::Identifier(expected_prefix.to_string()),
                                Token::Punctuation("(".to_string()),
                            ];
                            replacement.extend(expr_tokens);
                            replacement.push(Token::Punctuation(")".to_string()));

                            tokens.splice(eq_idx..semi, replacement);
                            i = semi + 4;
                            continue;
                        }
                    }
                }
            }
        }
        i += 1;
    }
}

pub fn process_ret_local(tokens: &mut Vec<Token>) {
    let mut i = 0;
    while i < tokens.len() {
        if let Token::Identifier(ref name) = tokens[i] {
            if name == "ret" {
                let mut eq_idx = i + 1;
                while eq_idx < tokens.len() && matches!(tokens[eq_idx], Token::Whitespace(_)) {
                    eq_idx += 1;
                }
                if eq_idx < tokens.len()
                    && matches!(tokens[eq_idx], Token::Punctuation(ref p) if p == "=")
                {
                    let mut val_idx = eq_idx + 1;
                    while val_idx < tokens.len() && matches!(tokens[val_idx], Token::Whitespace(_))
                    {
                        val_idx += 1;
                    }
                    if val_idx < tokens.len()
                        && matches!(tokens[val_idx], Token::Identifier(ref v) if v == "local_fragColor")
                    {
                        let mut next_idx = val_idx + 1;
                        while next_idx < tokens.len()
                            && matches!(tokens[next_idx], Token::Whitespace(_))
                        {
                            next_idx += 1;
                        }
                        if next_idx < tokens.len()
                            && matches!(tokens[next_idx], Token::Punctuation(ref p) if p == ";")
                        {
                            tokens.insert(val_idx + 1, Token::Punctuation(".".to_string()));
                            tokens.insert(val_idx + 2, Token::Identifier("xyz".to_string()));
                            i = val_idx + 3;
                            continue;
                        }
                    }
                }
            }
        }
        i += 1;
    }
}

pub fn process_implicit_swizzles(tokens: &mut Vec<Token>) {
    let mut statements = Vec::new();
    let mut current_stmt = Vec::new();
    for t in tokens.drain(..) {
        if let Token::Punctuation(ref p) = t {
            if p == ";" {
                current_stmt.push(t);
                statements.push(current_stmt);
                current_stmt = Vec::new();
                continue;
            }
        }
        current_stmt.push(t);
    }
    if !current_stmt.is_empty() {
        statements.push(current_stmt);
    }

    for stmt in &mut statements {
        // First find all lookup calls in this statement and their ranges
        let mut lookup_ranges = Vec::new();
        let mut i = 0;
        while i < stmt.len() {
            let is_lookup = if let Token::Identifier(ref name) = stmt[i] {
                name == "GetPixel"
                    || name == "GetBlur1"
                    || name == "GetBlur2"
                    || name == "GetBlur3"
                    || name == "tex2D"
            } else {
                false
            };
            if is_lookup {
                let mut open_idx = i + 1;
                while open_idx < stmt.len() && matches!(stmt[open_idx], Token::Whitespace(_)) {
                    open_idx += 1;
                }
                if open_idx < stmt.len()
                    && matches!(stmt[open_idx], Token::Punctuation(ref p) if p == "(")
                {
                    let mut depth = 1;
                    let mut close_idx = None;
                    for k in (open_idx + 1)..stmt.len() {
                        match stmt[k] {
                            Token::Punctuation(ref p) if p == "(" => depth += 1,
                            Token::Punctuation(ref p) if p == ")" => {
                                depth -= 1;
                                if depth == 0 {
                                    close_idx = Some(k);
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    if let Some(close) = close_idx {
                        lookup_ranges.push((open_idx, close));
                        i = close;
                    }
                }
            }
            i += 1;
        }

        // Now check if there is a UV variable outside all lookup ranges
        let mut has_uv_outside = false;
        for (idx, t) in stmt.iter().enumerate() {
            if let Token::Identifier(name) = t {
                if name == "uv"
                    || name == "uv_orig"
                    || name == "d_uv"
                    || name == "uv2"
                    || name == "my_uv"
                {
                    let inside_any = lookup_ranges
                        .iter()
                        .any(|&(start, end)| idx >= start && idx <= end);
                    if !inside_any {
                        has_uv_outside = true;
                        break;
                    }
                }
            }
        }

        if has_uv_outside {
            let mut i = 0;
            while i < stmt.len() {
                let is_lookup = if let Token::Identifier(ref name) = stmt[i] {
                    name == "GetPixel"
                        || name == "GetBlur1"
                        || name == "GetBlur2"
                        || name == "GetBlur3"
                        || name == "tex2D"
                } else {
                    false
                };

                if is_lookup {
                    let mut is_in_lum = false;
                    let mut prev = i;
                    while prev > 0 {
                        prev -= 1;
                        match stmt[prev] {
                            Token::Whitespace(_) | Token::Comment(_) => continue,
                            Token::Identifier(ref name) if name == "lum" => {
                                is_in_lum = true;
                                break;
                            }
                            _ => break,
                        }
                    }

                    if !is_in_lum {
                        let mut open_idx = i + 1;
                        while open_idx < stmt.len()
                            && matches!(stmt[open_idx], Token::Whitespace(_))
                        {
                            open_idx += 1;
                        }
                        if open_idx < stmt.len()
                            && matches!(stmt[open_idx], Token::Punctuation(ref p) if p == "(")
                        {
                            let mut depth = 1;
                            let mut close_idx = None;
                            for k in (open_idx + 1)..stmt.len() {
                                match stmt[k] {
                                    Token::Punctuation(ref p) if p == "(" => depth += 1,
                                    Token::Punctuation(ref p) if p == ")" => {
                                        depth -= 1;
                                        if depth == 0 {
                                            close_idx = Some(k);
                                            break;
                                        }
                                    }
                                    _ => {}
                                }
                            }

                            if let Some(close) = close_idx {
                                let mut next_idx = close + 1;
                                while next_idx < stmt.len()
                                    && matches!(stmt[next_idx], Token::Whitespace(_))
                                {
                                    next_idx += 1;
                                }
                                let has_swizzle = if next_idx < stmt.len() {
                                    if matches!(stmt[next_idx], Token::Punctuation(ref p) if p == ".")
                                    {
                                        let mut ident_idx = next_idx + 1;
                                        while ident_idx < stmt.len()
                                            && matches!(stmt[ident_idx], Token::Whitespace(_))
                                        {
                                            ident_idx += 1;
                                        }
                                        ident_idx < stmt.len()
                                            && matches!(stmt[ident_idx], Token::Identifier(_))
                                    } else {
                                        false
                                    }
                                } else {
                                    false
                                };

                                if !has_swizzle {
                                    stmt.insert(close + 1, Token::Punctuation(".".to_string()));
                                    stmt.insert(close + 2, Token::Identifier("xy".to_string()));
                                    i = close + 3;
                                    continue;
                                }
                            }
                        }
                    }
                }
                i += 1;
            }
        }
    }

    for stmt in statements {
        tokens.extend(stmt);
    }
}

pub fn translate_milkdrop_hlsl_to_glsl_tokenized(hlsl: &str, _is_warp: bool) -> String {
    let mut tokens = tokenize(hlsl);
    map_identifiers(&mut tokens);
    promote_integers(&mut tokens);
    comment_out_samplers(&mut tokens);
    process_mul_calls(&mut tokens);
    process_comma_vectors(&mut tokens);
    process_rand_frame(&mut tokens);
    process_assignments(&mut tokens);
    process_ret_local(&mut tokens);
    process_implicit_swizzles(&mut tokens);
    tokens_to_string(&tokens)
}

// ── Legacy Regex Helpers (for CPU buffer expressions) ──

static RE_HEX: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)\$x([0-9a-f]+)").expect("RE_HEX"));

static RE_CHAR: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"\$'([^'])'").expect("RE_CHAR"));

pub fn find_matching_paren(
    s: &str,
    open_idx: usize,
    open_char: u8,
    close_char: u8,
) -> Option<usize> {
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
            if matches!(
                b,
                b';' | b','
                    | b'='
                    | b'+'
                    | b'-'
                    | b'*'
                    | b'/'
                    | b'%'
                    | b'^'
                    | b'|'
                    | b'&'
                    | b'<'
                    | b'>'
                    | b'!'
            ) {
                break;
            }
        }
        idx -= 1;
    }

    idx
}

pub fn rewrite_buffer_expressions(eq: &str) -> String {
    let mut s = eq.to_string();

    s = RE_HEX
        .replace_all(&s, |caps: &regex::Captures| {
            let hex_str = &caps[1];
            if let Ok(val) = u64::from_str_radix(hex_str, 16) {
                format!("{}.0", val)
            } else {
                "0.0".to_string()
            }
        })
        .to_string();

    s = RE_CHAR
        .replace_all(&s, |caps: &regex::Captures| {
            let c_str = &caps[1];
            if let Some(c) = c_str.chars().next() {
                format!("{}.0", c as u32)
            } else {
                "0.0".to_string()
            }
        })
        .to_string();

    s = s
        .replace("$PI", "3.141592653589793")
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
                while open_paren_idx < s.len() && s.as_bytes()[open_paren_idx].is_ascii_whitespace()
                {
                    open_paren_idx += 1;
                }

                if open_paren_idx < s.len() && s.as_bytes()[open_paren_idx] == b'(' {
                    if let Some(close_paren_idx) =
                        find_matching_paren(&s, open_paren_idx, b'(', b')')
                    {
                        let idx_expr = s[open_paren_idx + 1..close_paren_idx].trim().to_string();

                        let mut next_idx = close_paren_idx + 1;
                        while next_idx < s.len() && s.as_bytes()[next_idx].is_ascii_whitespace() {
                            next_idx += 1;
                        }

                        if next_idx < s.len()
                            && s.as_bytes()[next_idx] == b'='
                            && (next_idx + 1 >= s.len() || s.as_bytes()[next_idx + 1] != b'=')
                        {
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

                    let is_assign = next_idx < s.len()
                        && s.as_bytes()[next_idx] == b'='
                        && (next_idx + 1 >= s.len() || s.as_bytes()[next_idx + 1] != b'=');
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
                            format!(
                                "assign_megabuf(({}) + ({}), {})",
                                base_expr, idx_expr, rhs_expr
                            )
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

pub fn strip_sampler_worms_declarations(input: &str) -> String {
    let mut tokens = tokenize(input);
    comment_out_samplers(&mut tokens);
    tokens_to_string(&tokens)
}

pub fn rewrite_q_vars_in_warp(input: &str) -> String {
    rewrite_q_vars_in_warp_tokenized(input)
}

pub fn rewrite_q_vars_in_warp_tokenized(input: &str) -> String {
    let mut tokens = tokenize(input);
    for t in &mut tokens {
        if let Token::Identifier(val) = t {
            let val_lower = val.to_lowercase();
            if val_lower.starts_with('q') && val_lower.len() >= 2 && val_lower.len() <= 3 {
                if let Ok(num) = val_lower[1..].parse::<u32>() {
                    if num >= 1 && num <= 32 {
                        *val = format!("q_vars.{}", val_lower);
                    }
                }
            }
        }
    }
    tokens_to_string(&tokens)
}

// ── Tests ──

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_q_var_assignment() {
        let result = rewrite_q_vars_in_warp("q1 = 0.5;");
        assert_eq!(result, "q_vars.q1 = 0.5;");
    }

    #[test]
    fn rewrites_q_var_reads() {
        let result = rewrite_q_vars_in_warp("x = q1 + q2;");
        assert_eq!(result, "x = q_vars.q1 + q_vars.q2;");
    }

    #[test]
    fn does_not_rewrite_q123_as_q1() {
        let result = rewrite_q_vars_in_warp("q123 = 1.0;");
        assert_eq!(result, "q123 = 1.0;");
    }

    #[test]
    fn rewrites_chained_q_vars() {
        let result = rewrite_q_vars_in_warp("q32 = q1;");
        assert_eq!(result, "q_vars.q32 = q_vars.q1;");
    }

    #[test]
    fn does_not_rewrite_q_uni_field_declarations() {
        let preamble_snippet = "layout(binding = 25) uniform MilkDropUniforms {\n    float q1_uni;\n    float q32_uni;\n};\n";
        let result = rewrite_q_vars_in_warp(preamble_snippet);
        assert_eq!(result, preamble_snippet);
    }

    #[test]
    fn rewrites_mixed_preset_0009_warp_snippet() {
        let input = "float z = q10*24*length(((uv1.x)*(uv1.y)));\n\
                     q25 = 1;\n\
                     ret = q25*(ret1*.99-.025) + (1-q25)* GetPixel(uv_orig);\n";
        let expected = "float z = q10*24.0*length(((uv1.x)*(uv1.y)));\n\
                        q25 = 1.0;\n\
                        ret = q25*(ret1*.99-.025) + (1.0-q25)* GetPixel(uv_orig);\n";
        let result = translate_milkdrop_hlsl_to_glsl_tokenized(input, true);
        assert_eq!(result, expected);
    }

    #[test]
    fn does_not_match_bare_decimal_numbers() {
        let input = "float z = q10*25*length(((uv1.x)*(uv1.y)));";
        let expected = "float z = q10*25.0*length(((uv1.x)*(uv1.y)));";
        let result = translate_milkdrop_hlsl_to_glsl_tokenized(input, true);
        assert_eq!(result, expected);
    }
}
