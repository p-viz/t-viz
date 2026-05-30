use evalexpr::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

static G_MEGABUF: OnceLock<Mutex<HashMap<usize, f64>>> = OnceLock::new();

fn get_gmegabuf() -> &'static Mutex<HashMap<usize, f64>> {
    G_MEGABUF.get_or_init(|| Mutex::new(HashMap::new()))
}

fn find_matching_paren(s: &str, open_idx: usize, open_char: u8, close_char: u8) -> Option<usize> {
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

fn find_rhs_end(s: &str, start_idx: usize) -> usize {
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

fn find_base_start(s: &str, bracket_idx: usize) -> usize {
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

fn rewrite_buffer_expressions(eq: &str) -> String {
    let mut s = eq.to_string();
    
    let re_hex = regex::Regex::new(r"(?i)\$x([0-9a-f]+)").unwrap();
    s = re_hex.replace_all(&s, |caps: &regex::Captures| {
        let hex_str = &caps[1];
        if let Ok(val) = u64::from_str_radix(hex_str, 16) {
            format!("{}.0", val)
        } else {
            "0.0".to_string()
        }
    }).to_string();

    let re_char = regex::Regex::new(r"\$'([^'])'").unwrap();
    s = re_char.replace_all(&s, |caps: &regex::Captures| {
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
        
        i += 1;
    }
    s
}


fn val_to_f64(v: &Value) -> Result<f64, EvalexprError> {
    if let Ok(f) = v.as_float() {
        Ok(f)
    } else if let Ok(i) = v.as_int() {
        Ok(i as f64)
    } else {
        Err(EvalexprError::expected_number(v.clone()))
    }
}

fn get_args(v: &Value) -> Vec<Value> {
    match v {
        Value::Tuple(vec) => vec.clone(),
        other => vec![other.clone()],
    }
}

fn get_context_f64<C: Context + ?Sized>(context: &C, name: &str, default: f64) -> f64 {
    context.get_value(name).and_then(|v| val_to_f64(v).ok()).unwrap_or(default)
}

fn get_map_f64(map: &HashMap<String, Value>, name: &str, default: f64) -> f64 {
    map.get(name).and_then(|v| val_to_f64(v).ok()).unwrap_or(default)
}

fn add_fn_1<F>(context: &mut HashMapContext, name: &str, f: F)
where
    F: Fn(f64) -> f64 + Clone + Send + Sync + 'static,
{
    let name_str = name.to_string();
    let func = Function::new(move |arg| {
        let args = get_args(arg);
        if args.len() != 1 {
            return Err(EvalexprError::CustomMessage(format!(
                "Expected 1 argument for {}, found {}", name_str, args.len()
            )));
        }
        let val = val_to_f64(&args[0])?;
        Ok(Value::Float(f(val)))
    });
    let _ = context.set_function(name.into(), func);
}

fn add_fn_2<F>(context: &mut HashMapContext, name: &str, f: F)
where
    F: Fn(f64, f64) -> f64 + Clone + Send + Sync + 'static,
{
    let name_str = name.to_string();
    let func = Function::new(move |arg| {
        let args = get_args(arg);
        if args.len() != 2 {
            return Err(EvalexprError::CustomMessage(format!(
                "Expected 2 arguments for {}, found {}", name_str, args.len()
            )));
        }
        let a = val_to_f64(&args[0])?;
        let b = val_to_f64(&args[1])?;
        Ok(Value::Float(f(a, b)))
    });
    let _ = context.set_function(name.into(), func);
}

fn create_math_context() -> HashMapContext {
    let mut context = HashMapContext::new();
    
    // Register custom functions
    add_fn_1(&mut context, "sin", |x| x.sin());
    add_fn_1(&mut context, "cos", |x| x.cos());
    add_fn_1(&mut context, "tan", |x| x.tan());
    add_fn_1(&mut context, "asin", |x| x.asin());
    add_fn_1(&mut context, "acos", |x| x.acos());
    add_fn_1(&mut context, "atan", |x| x.atan());
    add_fn_2(&mut context, "atan2", |y, x| y.atan2(x));
    add_fn_1(&mut context, "sqr", |x| x * x);
    add_fn_1(&mut context, "sqrt", |x| x.sqrt());
    add_fn_2(&mut context, "pow", |x, y| x.powf(y));
    add_fn_1(&mut context, "exp", |x| x.exp());
    add_fn_1(&mut context, "log", |x| x.ln());
    add_fn_1(&mut context, "log10", |x| x.log10());
    add_fn_1(&mut context, "abs", |x| x.abs());
    add_fn_1(&mut context, "sign", |x| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 });
    add_fn_2(&mut context, "min", |x, y| x.min(y));
    add_fn_2(&mut context, "max", |x, y| x.max(y));
    add_fn_1(&mut context, "int", |x| (x as i64) as f64);
    add_fn_1(&mut context, "rand", |x| rand::random::<f64>() * x);
    add_fn_2(&mut context, "equal", |a, b| if (a - b).abs() < 1e-9 { 1.0 } else { 0.0 });
    add_fn_2(&mut context, "above", |a, b| if a > b { 1.0 } else { 0.0 });
    add_fn_2(&mut context, "below", |a, b| if a < b { 1.0 } else { 0.0 });
    add_fn_2(&mut context, "sigmoid", |x, y| 1.0 / (1.0 + (-x * y).exp()));

    // if(cond, true_val, false_val)
    let if_func = Function::new(|arg| {
        let args = get_args(arg);
        if args.len() != 3 {
            return Err(EvalexprError::CustomMessage(format!(
                "Expected 3 arguments for if, found {}", args.len()
            )));
        }
        let cond = val_to_f64(&args[0])?;
        if cond > 0.0 {
            Ok(args[1].clone())
        } else {
            Ok(args[2].clone())
        }
    });
    let _ = context.set_function("if".into(), if_func);

    // loop(count, body)
    let loop_func = Function::new(|arg| {
        let args = get_args(arg);
        if args.len() != 2 {
            return Err(EvalexprError::CustomMessage(format!(
                "Expected 2 arguments for loop, found {}", args.len()
            )));
        }
        Ok(args[1].clone())
    });
    let _ = context.set_function("loop".into(), loop_func);

    // while(cond, body)
    let while_func = Function::new(|arg| {
        let args = get_args(arg);
        if args.len() != 2 {
            return Err(EvalexprError::CustomMessage(format!(
                "Expected 2 arguments for while, found {}", args.len()
            )));
        }
        Ok(args[1].clone())
    });
    let _ = context.set_function("while".into(), while_func);

    context
}

#[derive(Debug, Clone)]
enum ExprElement {
    Text(String),
    Group(Vec<ExprElement>),
}

fn parse_to_elements(s: &str) -> Vec<ExprElement> {
    let mut result = Vec::new();
    let mut current_text = String::new();
    let mut stack: Vec<Vec<ExprElement>> = Vec::new();
    
    for c in s.chars() {
        if c == '(' {
            if !current_text.is_empty() {
                result.push(ExprElement::Text(current_text.clone()));
                current_text.clear();
            }
            stack.push(result);
            result = Vec::new();
        } else if c == ')' {
            if !current_text.is_empty() {
                result.push(ExprElement::Text(current_text.clone()));
                current_text.clear();
            }
            if let Some(mut parent) = stack.pop() {
                parent.push(ExprElement::Group(result));
                result = parent;
            } else {
                current_text.push(')');
            }
        } else {
            current_text.push(c);
        }
    }
    if !current_text.is_empty() {
        result.push(ExprElement::Text(current_text));
    }
    while let Some(mut parent) = stack.pop() {
        parent.push(ExprElement::Group(result));
        result = parent;
    }
    result
}

fn split_by_char(elements: &[ExprElement], separator: char) -> Vec<Vec<ExprElement>> {
    let mut parts = Vec::new();
    let mut current_part = Vec::new();
    
    for el in elements {
        match el {
            ExprElement::Text(s) => {
                let mut last_idx = 0;
                for (idx, c) in s.char_indices() {
                    if c == separator {
                        let before = &s[last_idx..idx];
                        current_part.push(ExprElement::Text(before.to_string()));
                        parts.push(current_part);
                        current_part = Vec::new();
                        last_idx = idx + 1;
                    }
                }
                let remaining = &s[last_idx..];
                current_part.push(ExprElement::Text(remaining.to_string()));
            }
            ExprElement::Group(_) => {
                current_part.push(el.clone());
            }
        }
    }
    parts.push(current_part);
    parts
}

fn contains_char(elements: &[ExprElement], target: char) -> bool {
    for el in elements {
        if let ExprElement::Text(s) = el {
            if s.contains(target) {
                return true;
            }
        }
    }
    false
}

fn preprocess_elements(elements: &[ExprElement]) -> String {
    let args = split_by_char(elements, ',');
    let mut preprocessed_args = Vec::new();
    
    for arg in args {
        if contains_char(&arg, ';') {
            let prep = preprocess_elements_raw(&arg);
            let trimmed = prep.trim();
            if !trimmed.is_empty() {
                preprocessed_args.push(format!("({})", trimmed));
            }
        } else {
            let prep = preprocess_elements_raw(&arg);
            preprocessed_args.push(prep);
        }
    }
    preprocessed_args.join(", ")
}

fn preprocess_elements_raw(elements: &[ExprElement]) -> String {
    let mut result = String::new();
    for el in elements {
        match el {
            ExprElement::Text(s) => {
                result.push_str(s);
            }
            ExprElement::Group(inner) => {
                result.push('(');
                result.push_str(&preprocess_elements(inner));
                result.push(')');
            }
        }
    }
    result
}

fn parse_equations(eqs: &[String]) -> Vec<Node> {
    let mut nodes = Vec::new();
    for eq in eqs {
        let clean_eq = if let Some(comment_pos) = eq.find("//") {
            &eq[..comment_pos]
        } else {
            eq
        };
        let eq_rewritten = rewrite_buffer_expressions(clean_eq);
        let elements = parse_to_elements(&eq_rewritten);
        let statements = split_by_char(&elements, ';');
        for stmt in statements {
            let prep = preprocess_elements_raw(&stmt);
            let trimmed = prep.trim();
            if trimmed.is_empty() {
                continue;
            }
            let trimmed_lower = trimmed.to_lowercase();
            match build_operator_tree(&trimmed_lower) {
                Ok(node) => nodes.push(node),
                Err(e) => {
                    tracing::warn!("Failed to parse equation '{}': {}", trimmed_lower, e);
                }
            }
        }
    }
    nodes
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct WarpVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct GeometryVertex {
    pub position: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct DynamicDrawCall {
    pub pipeline_type: String,
    pub vertex_offset: u32,
    pub vertex_count: u32,
}

pub struct MathEngine {
    per_frame_ast: Vec<Node>,
    per_vertex_ast: Vec<Node>,
    custom_wave_per_frame_ast: [Vec<Node>; 4],
    custom_wave_per_point_ast: [Vec<Node>; 4],
    custom_shape_per_frame_ast: [Vec<Node>; 4],
    custom_wave_t_vars: [[f64; 8]; 4],
    pub context: HashMapContext,
    params: HashMap<String, f32>,
    bass_att: f64,
    mid_att: f64,
    treble_att: f64,
    frame_count: f64,
    custom_wave_states: [HashMap<String, Value>; 4],
    custom_shape_init_states: Vec<HashMap<String, Value>>,
    custom_shape_states: Vec<Vec<HashMap<String, Value>>>,
}

impl MathEngine {
    pub fn new(
        per_frame_init_eqs: &[String],
        per_frame_eqs: &[String],
        per_vertex_eqs: &[String],
        custom_wave_init_eqs: &[Vec<String>; 4],
        custom_wave_per_frame_eqs: &[Vec<String>; 4],
        custom_wave_per_point_eqs: &[Vec<String>; 4],
        custom_shape_init_eqs: &[Vec<String>; 4],
        custom_shape_per_frame_eqs: &[Vec<String>; 4],
        initial_params: HashMap<String, f32>,
    ) -> Self {
        let per_frame_ast = parse_equations(per_frame_eqs);
        let per_vertex_ast = parse_equations(per_vertex_eqs);

        let custom_wave_per_frame_ast = [
            parse_equations(&custom_wave_per_frame_eqs[0]),
            parse_equations(&custom_wave_per_frame_eqs[1]),
            parse_equations(&custom_wave_per_frame_eqs[2]),
            parse_equations(&custom_wave_per_frame_eqs[3]),
        ];

        let custom_wave_per_point_ast = [
            parse_equations(&custom_wave_per_point_eqs[0]),
            parse_equations(&custom_wave_per_point_eqs[1]),
            parse_equations(&custom_wave_per_point_eqs[2]),
            parse_equations(&custom_wave_per_point_eqs[3]),
        ];

        let custom_shape_per_frame_ast = [
            parse_equations(&custom_shape_per_frame_eqs[0]),
            parse_equations(&custom_shape_per_frame_eqs[1]),
            parse_equations(&custom_shape_per_frame_eqs[2]),
            parse_equations(&custom_shape_per_frame_eqs[3]),
        ];

        let mut context = create_math_context();

        let megabuf = Arc::new(Mutex::new(HashMap::new()));
        
        let megabuf_c1 = megabuf.clone();
        let read_megabuf_func = Function::new(move |arg| {
            let args = get_args(arg);
            if args.len() != 1 {
                return Err(EvalexprError::CustomMessage("Expected 1 argument for read_megabuf".to_string()));
            }
            let idx = val_to_f64(&args[0])?.round() as usize;
            let val = megabuf_c1.lock().unwrap().get(&idx).copied().unwrap_or(0.0);
            Ok(Value::Float(val))
        });
        let _ = context.set_function("read_megabuf".into(), read_megabuf_func);
        
        let megabuf_c2 = megabuf.clone();
        let assign_megabuf_func = Function::new(move |arg| {
            let args = get_args(arg);
            if args.len() != 2 {
                return Err(EvalexprError::CustomMessage("Expected 2 arguments for assign_megabuf".to_string()));
            }
            let idx = val_to_f64(&args[0])?.round() as usize;
            let val = val_to_f64(&args[1])?;
            megabuf_c2.lock().unwrap().insert(idx, val);
            Ok(Value::Float(val))
        });
        let _ = context.set_function("assign_megabuf".into(), assign_megabuf_func);

        let read_gmegabuf_func = Function::new(move |arg| {
            let args = get_args(arg);
            if args.len() != 1 {
                return Err(EvalexprError::CustomMessage("Expected 1 argument for read_gmegabuf".to_string()));
            }
            let idx = val_to_f64(&args[0])?.round() as usize;
            let val = get_gmegabuf().lock().unwrap().get(&idx).copied().unwrap_or(0.0);
            Ok(Value::Float(val))
        });
        let _ = context.set_function("read_gmegabuf".into(), read_gmegabuf_func);
        
        let assign_gmegabuf_func = Function::new(move |arg| {
            let args = get_args(arg);
            if args.len() != 2 {
                return Err(EvalexprError::CustomMessage("Expected 2 arguments for assign_gmegabuf".to_string()));
            }
            let idx = val_to_f64(&args[0])?.round() as usize;
            let val = val_to_f64(&args[1])?;
            get_gmegabuf().lock().unwrap().insert(idx, val);
            Ok(Value::Float(val))
        });
        let _ = context.set_function("assign_gmegabuf".into(), assign_gmegabuf_func);

        for (k, v) in &initial_params {
            let _ = context.set_value(k.to_lowercase(), Value::Float(*v as f64));
        }

        for i in 1..=32 {
            let name = format!("q{}", i);
            if context.get_value(&name).is_none() {
                let _ = context.set_value(name, Value::Float(0.0));
            }
        }

        let re_var = regex::Regex::new(r"\b[a-zA-Z_][a-zA-Z0-9_]*\b").unwrap();
        let mut found_vars = std::collections::HashSet::new();

        let all_eqs = per_frame_init_eqs.iter()
            .chain(per_frame_eqs.iter())
            .chain(per_vertex_eqs.iter())
            .chain(custom_wave_init_eqs.iter().flatten())
            .chain(custom_wave_per_frame_eqs.iter().flatten())
            .chain(custom_wave_per_point_eqs.iter().flatten())
            .chain(custom_shape_init_eqs.iter().flatten())
            .chain(custom_shape_per_frame_eqs.iter().flatten());

        for eq in all_eqs {
            let eq_rewritten = rewrite_buffer_expressions(eq);
            for cap in re_var.captures_iter(&eq_rewritten) {
                let var_name = cap[0].to_lowercase();
                let is_fn = matches!(
                    var_name.as_str(),
                    "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "atan2" |
                    "sqr" | "sqrt" | "pow" | "exp" | "log" | "log10" | "abs" |
                    "sign" | "min" | "max" | "int" | "rand" | "equal" | "above" |
                    "below" | "sigmoid" | "if" | "loop" | "while" | "true" | "false" |
                    "read_megabuf" | "assign_megabuf" | "read_gmegabuf" | "assign_gmegabuf"
                );
                if !is_fn {
                    found_vars.insert(var_name);
                }
            }
        }
        for var in found_vars {
            if context.get_value(&var).is_none() {
                let _ = context.set_value(var, Value::Float(0.0));
            }
        }

        let per_frame_init_ast = parse_equations(per_frame_init_eqs);
        for node in &per_frame_init_ast {
            let _ = node.eval_with_context_mut(&mut context);
        }

        let mut custom_wave_t_vars = [[0.0; 8]; 4];
        let mut custom_wave_states = [
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
        ];
        let mut custom_shape_init_states = vec![HashMap::new(); 4];

        for w_idx in 0..4 {
            let mut wave_ctx = VertexContext {
                local_vars: &mut custom_wave_states[w_idx],
                parent: &context,
            };
            let wave_init_ast = parse_equations(&custom_wave_init_eqs[w_idx]);
            for node in &wave_init_ast {
                let _ = node.eval_with_context_mut(&mut wave_ctx);
            }
            for i in 1..=8 {
                let t_name = format!("t{}", i);
                let t_val = wave_ctx.get_value(&t_name)
                    .and_then(|v| val_to_f64(v).ok())
                    .unwrap_or(0.0);
                custom_wave_t_vars[w_idx][i - 1] = t_val;
            }
        }

        for s_idx in 0..4 {
            let mut shape_ctx = VertexContext {
                local_vars: &mut custom_shape_init_states[s_idx],
                parent: &context,
            };
            let shape_init_ast = parse_equations(&custom_shape_init_eqs[s_idx]);
            for node in &shape_init_ast {
                let _ = node.eval_with_context_mut(&mut shape_ctx);
            }
        }

        let custom_shape_states = vec![Vec::new(); 4];


        Self {
            per_frame_ast,
            per_vertex_ast,
            custom_wave_per_frame_ast,
            custom_wave_per_point_ast,
            custom_shape_per_frame_ast,
            custom_wave_t_vars,
            context,
            params: initial_params,
            bass_att: 0.0,
            mid_att: 0.0,
            treble_att: 0.0,
            frame_count: 0.0,
            custom_wave_states,
            custom_shape_init_states,
            custom_shape_states,
        }
    }

    pub fn has_per_vertex(&self) -> bool {
        !self.per_vertex_ast.is_empty()
    }

    pub fn run_per_frame(
        &mut self,
        features: &crate::fft::features::AudioFeatures,
        time: f32,
        dt: f32,
        resolution: (u32, u32),
    ) {
        self.frame_count += 1.0;

        // Smooth bands for bass_att, mid_att, treble_att
        self.bass_att = self.bass_att * 0.9 + (features.bass_rel as f64) * 0.1;
        self.mid_att = self.mid_att * 0.9 + (features.mid_rel as f64) * 0.1;
        self.treble_att = self.treble_att * 0.9 + (features.treble_rel as f64) * 0.1;

        // Set inputs
        let _ = self.context.set_value("time".into(), Value::Float(time as f64));
        let _ = self.context.set_value("fps".into(), Value::Float(if dt > 0.0 { 1.0 / dt as f64 } else { 60.0 }));
        let _ = self.context.set_value("frame".into(), Value::Float(self.frame_count));
        let _ = self.context.set_value("bass".into(), Value::Float(features.bass_rel as f64));
        let _ = self.context.set_value("mid".into(), Value::Float(features.mid_rel as f64));
        let _ = self.context.set_value("treble".into(), Value::Float(features.treble_rel as f64));
        let _ = self.context.set_value("treb".into(), Value::Float(features.treble_rel as f64));
        let _ = self.context.set_value("bass_att".into(), Value::Float(self.bass_att));
        let _ = self.context.set_value("mid_att".into(), Value::Float(self.mid_att));
        let _ = self.context.set_value("treble_att".into(), Value::Float(self.treble_att));
        let _ = self.context.set_value("treb_att".into(), Value::Float(self.treble_att));

        // Set resolution/aspect ratio values
        let w = resolution.0 as f64;
        let h = resolution.1 as f64;
        let aspectx = if w > 0.0 && h > 0.0 { (h / w).min(1.0) } else { 1.0 };
        let aspecty = if w > 0.0 && h > 0.0 { (w / h).min(1.0) } else { 1.0 };
        let _ = self.context.set_value("aspectx".into(), Value::Float(aspectx));
        let _ = self.context.set_value("aspecty".into(), Value::Float(aspecty));
        let scale = if h > 0.0 { 1080.0 / h } else { 1.0 };
        let _ = self.context.set_value("pixelsx".into(), Value::Float(w * scale));
        let _ = self.context.set_value("pixelsy".into(), Value::Float(h * scale));

        // Reset standard parameters to default / preset initial values
        let defaults = [
            ("zoom", 1.0), ("zoomexp", 1.0), ("rot", 0.0), ("warp", 0.0),
            ("cx", 0.5), ("cy", 0.5), ("dx", 0.0), ("dy", 0.0),
            ("sx", 1.0), ("sy", 1.0),
            ("wave_r", 1.0), ("wave_g", 0.0), ("wave_b", 0.0), ("wave_a", 1.0),
            ("wave_x", 0.5), ("wave_y", 0.5),
            ("nwavemode", 0.0), ("fwavescale", 1.0), ("fwavealpha", 1.0),
            ("fwavesmoothing", 0.0), ("fwavenwaveparam", 0.0),
            ("badditivewaves", 0.0), ("bwaveusedots", 0.0), ("bwavethick", 0.0),
            ("bmaximizewavecolor", 1.0), ("bmodwavealphabyvolume", 0.0),
            ("ob_size", 0.0), ("ob_r", 0.0), ("ob_g", 0.0), ("ob_b", 0.0), ("ob_a", 0.0),
            ("ib_size", 0.0), ("ib_r", 0.0), ("ib_g", 0.0), ("ib_b", 0.0), ("ib_a", 0.0),
            ("mv_r", 0.0), ("mv_g", 0.0), ("mv_b", 0.0), ("mv_a", 0.0),
            ("mv_x", 64.0), ("mv_y", 48.0), ("mv_l", 0.0), ("mv_dx", 0.0), ("mv_dy", 0.0),
            ("fdecay", 0.98), ("fgammaadj", 1.0),
            ("fvideoechozoom", 1.0), ("fvideoechoalpha", 0.0), ("nvideoorientation", 0.0),
            ("darkencenter", 0.0), ("bwrap", 0.0), ("binvert", 0.0),
            ("bbrighten", 0.0), ("bdarken", 0.0), ("bsolarize", 0.0),
        ];

        for (name, def) in &defaults {
            let val = self.params.get(*name).copied().unwrap_or(*def) as f64;
            let _ = self.context.set_value(name.to_string(), Value::Float(val));
        }

        // meshx/meshy for per-vertex context
        let _ = self.context.set_value("meshx".into(), Value::Float(32.0));
        let _ = self.context.set_value("meshy".into(), Value::Float(24.0));

        // Run per_frame equations
        for node in &self.per_frame_ast {
            let _res: Result<Value, EvalexprError> = node.eval_with_context_mut(&mut self.context);
        }
    }

    pub fn get_param_float(&self, name: &str, default: f64) -> f64 {
        get_context_f64(&self.context, name, default)
    }

    pub fn get_q_values(&self) -> [f32; 32] {
        let mut q_vals = [0.0f32; 32];
        for i in 1..=32 {
            let name = format!("q{}", i);
            q_vals[i - 1] = get_context_f64(&self.context, &name, 0.0) as f32;
        }
        q_vals
    }

    pub fn generate_warp_mesh(&self, grid_w: u32, grid_h: u32) -> Vec<WarpVertex> {
        let mut vertices = Vec::new();

        // Standard variables computed in per_frame
        let frame_zoom = get_context_f64(&self.context, "zoom", 1.0);
        let frame_zoomexp = get_context_f64(&self.context, "zoomexp", 1.0);
        let frame_rot = get_context_f64(&self.context, "rot", 0.0);
        let frame_warp = get_context_f64(&self.context, "warp", 0.0);
        let frame_cx = get_context_f64(&self.context, "cx", 0.5);
        let frame_cy = get_context_f64(&self.context, "cy", 0.5);
        let frame_dx = get_context_f64(&self.context, "dx", 0.0);
        let frame_dy = get_context_f64(&self.context, "dy", 0.0);
        let frame_sx = get_context_f64(&self.context, "sx", 1.0);
        let frame_sy = get_context_f64(&self.context, "sy", 1.0);

        // We build a grid of grid_w x grid_h cells, which means (grid_w+1) x (grid_h+1) vertices.
        for y_idx in 0..grid_h {
            for x_idx in 0..grid_w {
                let pts = [
                    (x_idx, y_idx),
                    (x_idx + 1, y_idx),
                    (x_idx, y_idx + 1),
                    (x_idx, y_idx + 1),
                    (x_idx + 1, y_idx),
                    (x_idx + 1, y_idx + 1),
                ];

                for (cx_idx, cy_idx) in pts {
                    let u_norm = cx_idx as f64 / grid_w as f64;
                    let v_norm = cy_idx as f64 / grid_h as f64;

                    // Compute vertex variables
                    let vx = u_norm;
                    let vy = v_norm;
                    let dx_c = vx - frame_cx;
                    let dy_c = vy - frame_cy;
                    let aspectx = get_context_f64(&self.context, "aspectx", 1.0);
                    let aspecty = get_context_f64(&self.context, "aspecty", 1.0);
                    let dx_c_scaled = dx_c * aspectx;
                    let dy_c_scaled = dy_c * aspecty;
                    let rad = (dx_c_scaled * dx_c_scaled + dy_c_scaled * dy_c_scaled).sqrt();
                    let ang = dy_c_scaled.atan2(dx_c_scaled);

                    let mut v_zoom = frame_zoom;
                    let mut v_zoomexp = frame_zoomexp;
                    let mut v_rot = frame_rot;
                    let mut v_warp = frame_warp;
                    let mut v_cx = frame_cx;
                    let mut v_cy = frame_cy;
                    let mut v_dx = frame_dx;
                    let mut v_dy = frame_dy;
                    let mut v_sx = frame_sx;
                    let mut v_sy = frame_sy;

                    if !self.per_vertex_ast.is_empty() {
                        let mut local_vars = HashMap::with_capacity(16);
                        local_vars.insert("x".to_string(), Value::Float(vx));
                        local_vars.insert("y".to_string(), Value::Float(vy));
                        local_vars.insert("rad".to_string(), Value::Float(rad));
                        local_vars.insert("ang".to_string(), Value::Float(ang));

                        let mut v_context = VertexContext {
                            local_vars: &mut local_vars,
                            parent: &self.context,
                        };

                        for node in &self.per_vertex_ast {
                            let _res: Result<Value, EvalexprError> = node.eval_with_context_mut(&mut v_context);
                        }

                        // Read back modified parameters
                        v_zoom = get_context_f64(&v_context, "zoom", v_zoom);
                        v_zoomexp = get_context_f64(&v_context, "zoomexp", v_zoomexp);
                        v_rot = get_context_f64(&v_context, "rot", v_rot);
                        v_warp = get_context_f64(&v_context, "warp", v_warp);
                        v_cx = get_context_f64(&v_context, "cx", v_cx);
                        v_cy = get_context_f64(&v_context, "cy", v_cy);
                        v_dx = get_context_f64(&v_context, "dx", v_dx);
                        v_dy = get_context_f64(&v_context, "dy", v_dy);
                        v_sx = get_context_f64(&v_context, "sx", v_sx);
                        v_sy = get_context_f64(&v_context, "sy", v_sy);
                    }

                    // Apply warp calculation
                    let mut dx_center = vx - v_cx;
                    let mut dy_center = vy - v_cy;

                    // Apply zoom & zoomexp
                    if v_zoom != 1.0 || v_zoomexp != 1.0 {
                        let zoom_pow = if v_zoomexp != 1.0 {
                            v_zoom.powf(v_zoomexp.powf(rad * 2.0 - 1.0))
                        } else {
                            v_zoom
                        };
                        if zoom_pow != 0.0 {
                            dx_center /= zoom_pow;
                            dy_center /= zoom_pow;
                        }
                    }

                    // Apply rotation
                    if v_rot != 0.0 {
                        let cos_r = v_rot.cos();
                        let sin_r = v_rot.sin();
                        let rx = dx_center * cos_r - dy_center * sin_r;
                        let ry = dx_center * sin_r + dy_center * cos_r;
                        dx_center = rx;
                        dy_center = ry;
                    }

                    // Apply scale
                    if v_sx != 1.0 && v_sx != 0.0 { dx_center /= v_sx; }
                    if v_sy != 1.0 && v_sy != 0.0 { dy_center /= v_sy; }

                    // Apply warp noise term (high frequency warp distortion)
                    if v_warp > 0.0 {
                        dx_center += (u_norm * 30.0 + v_norm * 25.0).sin() * 0.002 * v_warp;
                        dy_center += (u_norm * 25.0 + v_norm * 30.0).cos() * 0.002 * v_warp;
                    }

                    // Translate back and apply shifts
                    let warped_u = dx_center + v_cx - v_dx;
                    let warped_v = dy_center + v_cy - v_dy;

                    let pos_x = (u_norm as f32) * 2.0 - 1.0;
                    let pos_y = (v_norm as f32) * 2.0 - 1.0;

                    vertices.push(WarpVertex {
                        position: [pos_x, -pos_y],
                        uv: [warped_u as f32, warped_v as f32],
                    });
                }
            }
        }

        vertices
    }

    pub fn evaluate_custom_geometry(
        &mut self,
        features: &crate::fft::features::AudioFeatures,
        out_vertices: &mut Vec<GeometryVertex>,
        out_draw_calls: &mut Vec<DynamicDrawCall>,
    ) {
        let aspectx = get_context_f64(&self.context, "aspectx", 1.0);
        let aspecty = get_context_f64(&self.context, "aspecty", 1.0);

        // 1. Evaluate custom shapes
        for s_idx in 0..4 {
            let enabled_key = format!("shapecode_{}_enabled", s_idx);
            let enabled = get_context_f64(&self.context, &enabled_key, 0.0) != 0.0;
            if !enabled { continue; }

            let s_x = get_context_f64(&self.context, &format!("shapecode_{}_x", s_idx), 0.5);
            let s_y = get_context_f64(&self.context, &format!("shapecode_{}_y", s_idx), 0.5);
            let s_rad = get_context_f64(&self.context, &format!("shapecode_{}_rad", s_idx), 0.1);
            let s_ang = get_context_f64(&self.context, &format!("shapecode_{}_ang", s_idx), 0.0);
            let s_r = get_context_f64(&self.context, &format!("shapecode_{}_r", s_idx), 1.0);
            let s_g = get_context_f64(&self.context, &format!("shapecode_{}_g", s_idx), 1.0);
            let s_b = get_context_f64(&self.context, &format!("shapecode_{}_b", s_idx), 1.0);
            let s_a = get_context_f64(&self.context, &format!("shapecode_{}_a", s_idx), 1.0);

            let s_r2 = get_context_f64(&self.context, &format!("shapecode_{}_r2", s_idx), s_r);
            let s_g2 = get_context_f64(&self.context, &format!("shapecode_{}_g2", s_idx), s_g);
            let s_b2 = get_context_f64(&self.context, &format!("shapecode_{}_b2", s_idx), s_b);
            let s_a2 = get_context_f64(&self.context, &format!("shapecode_{}_a2", s_idx), s_a);

            let s_border_r = get_context_f64(&self.context, &format!("shapecode_{}_border_r", s_idx), 1.0);
            let s_border_g = get_context_f64(&self.context, &format!("shapecode_{}_border_g", s_idx), 1.0);
            let s_border_b = get_context_f64(&self.context, &format!("shapecode_{}_border_b", s_idx), 1.0);
            let s_border_a = get_context_f64(&self.context, &format!("shapecode_{}_border_a", s_idx), 0.0);

            let s_textured = get_context_f64(&self.context, &format!("shapecode_{}_textured", s_idx), 0.0) != 0.0;
            let s_tex_ang = get_context_f64(&self.context, &format!("shapecode_{}_tex_ang", s_idx), 0.0);
            let s_tex_zoom = get_context_f64(&self.context, &format!("shapecode_{}_tex_zoom", s_idx), 1.0);
            let sides = get_context_f64(&self.context, &format!("shapecode_{}_sides", s_idx), 4.0) as usize;
            let sides = sides.clamp(3, 100);
            let num_inst = get_context_f64(&self.context, &format!("shapecode_{}_num_inst", s_idx), 1.0) as usize;
            let num_inst = num_inst.clamp(1, 1024);
            let additive = get_context_f64(&self.context, &format!("shapecode_{}_additive", s_idx), 0.0) != 0.0;
            let thick_outline = get_context_f64(&self.context, &format!("shapecode_{}_thickoutline", s_idx), 0.0) != 0.0;

            let states_len = self.custom_shape_states[s_idx].len();
            if states_len < num_inst {
                self.custom_shape_states[s_idx].resize(num_inst, self.custom_shape_init_states[s_idx].clone());
            }

            for inst in 0..num_inst {
                let mut local_vars = self.custom_shape_states[s_idx][inst].clone();
                local_vars.insert("instance".to_string(), Value::Float(inst as f64));
                local_vars.insert("num_inst".to_string(), Value::Float(num_inst as f64));
                local_vars.insert("x".to_string(), Value::Float(s_x));
                local_vars.insert("y".to_string(), Value::Float(s_y));
                local_vars.insert("rad".to_string(), Value::Float(s_rad));
                local_vars.insert("ang".to_string(), Value::Float(s_ang));
                local_vars.insert("r".to_string(), Value::Float(s_r));
                local_vars.insert("g".to_string(), Value::Float(s_g));
                local_vars.insert("b".to_string(), Value::Float(s_b));
                local_vars.insert("a".to_string(), Value::Float(s_a));
                local_vars.insert("r2".to_string(), Value::Float(s_r2));
                local_vars.insert("g2".to_string(), Value::Float(s_g2));
                local_vars.insert("b2".to_string(), Value::Float(s_b2));
                local_vars.insert("a2".to_string(), Value::Float(s_a2));
                local_vars.insert("border_r".to_string(), Value::Float(s_border_r));
                local_vars.insert("border_g".to_string(), Value::Float(s_border_g));
                local_vars.insert("border_b".to_string(), Value::Float(s_border_b));
                local_vars.insert("border_a".to_string(), Value::Float(s_border_a));
                local_vars.insert("sides".to_string(), Value::Float(sides as f64));
                local_vars.insert("textured".to_string(), Value::Float(if s_textured { 1.0 } else { 0.0 }));
                local_vars.insert("tex_ang".to_string(), Value::Float(s_tex_ang));
                local_vars.insert("tex_zoom".to_string(), Value::Float(s_tex_zoom));

                for k in 1..=8 {
                    let t_name = format!("t{}", k);
                    if !local_vars.contains_key(&t_name) {
                        let val = get_context_f64(&self.context, &t_name, 0.0);
                        local_vars.insert(t_name, Value::Float(val));
                    }
                }

                {
                    let mut shape_ctx = VertexContext {
                        local_vars: &mut local_vars,
                        parent: &self.context,
                    };

                    for node in &self.custom_shape_per_frame_ast[s_idx] {
                        let _res: Result<Value, EvalexprError> = node.eval_with_context_mut(&mut shape_ctx);
                    }
                }

                self.custom_shape_states[s_idx][inst] = local_vars.clone();

                let fx = get_map_f64(&local_vars, "x", s_x);
                let fy = get_map_f64(&local_vars, "y", s_y);
                let frad = get_map_f64(&local_vars, "rad", s_rad);
                let fang = get_map_f64(&local_vars, "ang", s_ang);
                let fr = get_map_f64(&local_vars, "r", s_r);
                let fg = get_map_f64(&local_vars, "g", s_g);
                let fb = get_map_f64(&local_vars, "b", s_b);
                let fa = get_map_f64(&local_vars, "a", s_a);
                let fr2 = get_map_f64(&local_vars, "r2", s_r2);
                let fg2 = get_map_f64(&local_vars, "g2", s_g2);
                let fb2 = get_map_f64(&local_vars, "b2", s_b2);
                let fa2 = get_map_f64(&local_vars, "a2", s_a2);
                let fborder_r = get_map_f64(&local_vars, "border_r", s_border_r);
                let fborder_g = get_map_f64(&local_vars, "border_g", s_border_g);
                let fborder_b = get_map_f64(&local_vars, "border_b", s_border_b);
                let fborder_a = get_map_f64(&local_vars, "border_a", s_border_a);
                let fsides = get_map_f64(&local_vars, "sides", sides as f64) as usize;
                let fsides = fsides.clamp(3, 100);
                let ftextured = get_map_f64(&local_vars, "textured", if s_textured { 1.0 } else { 0.0 }) != 0.0;
                let ftex_ang = get_map_f64(&local_vars, "tex_ang", s_tex_ang);
                let ftex_zoom = get_map_f64(&local_vars, "tex_zoom", s_tex_zoom);
                let _ = (ftextured, ftex_ang, ftex_zoom);

                let cx = fx * 2.0 - 1.0;
                let cy = fy * 2.0 - 1.0;

                let center_vertex = GeometryVertex {
                    position: [cx as f32, cy as f32],
                    color: [fr as f32, fg as f32, fb as f32, fa as f32],
                };

                let mut perimeter = Vec::with_capacity(fsides);
                for j in 0..fsides {
                    let theta = fang + (j as f64) * 2.0 * std::f64::consts::PI / (fsides as f64);
                    let vx = cx + frad * 2.0 * theta.cos() * aspectx;
                    let vy = cy + frad * 2.0 * theta.sin() * aspecty;
                    perimeter.push(GeometryVertex {
                        position: [vx as f32, vy as f32],
                        color: [fr2 as f32, fg2 as f32, fb2 as f32, fa2 as f32],
                    });
                }

                let mut shape_vertices = Vec::with_capacity(fsides * 3);
                for j in 0..fsides {
                    shape_vertices.push(center_vertex);
                    shape_vertices.push(perimeter[j]);
                    shape_vertices.push(perimeter[(j + 1) % fsides]);
                }

                let fill_pipeline = if additive { "shape_fill_additive" } else { "shape_fill" };
                let fill_offset = out_vertices.len() as u32;
                let fill_count = shape_vertices.len() as u32;
                out_vertices.extend(shape_vertices);

                out_draw_calls.push(DynamicDrawCall {
                    pipeline_type: fill_pipeline.to_string(),
                    vertex_offset: fill_offset,
                    vertex_count: fill_count,
                });

                if fborder_a > 0.0 {
                    let mut border_vertices = Vec::with_capacity(fsides + 1);
                    for j in 0..=fsides {
                        let idx = j % fsides;
                        border_vertices.push(GeometryVertex {
                            position: perimeter[idx].position,
                            color: [fborder_r as f32, fborder_g as f32, fborder_b as f32, fborder_a as f32],
                        });
                    }

                    let border_pipeline = if additive { "line_additive" } else { "line" };
                    let border_offset = out_vertices.len() as u32;
                    let border_count = border_vertices.len() as u32;
                    out_vertices.extend(border_vertices);

                    out_draw_calls.push(DynamicDrawCall {
                        pipeline_type: border_pipeline.to_string(),
                        vertex_offset: border_offset,
                        vertex_count: border_count,
                    });

                    if thick_outline {
                        out_draw_calls.push(DynamicDrawCall {
                            pipeline_type: border_pipeline.to_string(),
                            vertex_offset: border_offset,
                            vertex_count: border_count,
                        });
                    }
                }
            }
        }

        // 2. Evaluate custom waves
        for w_idx in 0..4 {
            let enabled_key = format!("wavecode_{}_enabled", w_idx);
            let enabled = get_context_f64(&self.context, &enabled_key, 0.0) != 0.0;
            if !enabled { continue; }

            let w_r = get_context_f64(&self.context, &format!("wavecode_{}_r", w_idx), 1.0);
            let w_g = get_context_f64(&self.context, &format!("wavecode_{}_g", w_idx), 1.0);
            let w_b = get_context_f64(&self.context, &format!("wavecode_{}_b", w_idx), 1.0);
            let w_a = get_context_f64(&self.context, &format!("wavecode_{}_a", w_idx), 1.0);
            let w_x = get_context_f64(&self.context, &format!("wavecode_{}_x", w_idx), 0.5);
            let w_y = get_context_f64(&self.context, &format!("wavecode_{}_y", w_idx), 0.5);
            let samples = get_context_f64(&self.context, &format!("wavecode_{}_samples", w_idx), 512.0) as usize;
            let samples = samples.clamp(1, 1024);
            let b_spectrum = get_context_f64(&self.context, &format!("wavecode_{}_bspectrum", w_idx), 0.0) != 0.0;
            let w_mode = get_context_f64(&self.context, &format!("wavecode_{}_mode", w_idx), 1.0) as usize;
            let b_use_dots = if w_mode == 0 {
                true
            } else {
                get_context_f64(&self.context, &format!("wavecode_{}_busedots", w_idx), 0.0) != 0.0
            };
            let b_draw_thick = get_context_f64(&self.context, &format!("wavecode_{}_bdrawthick", w_idx), 0.0) != 0.0;
            let b_additive = get_context_f64(&self.context, &format!("wavecode_{}_badditive", w_idx), 0.0) != 0.0;
            let scaling = get_context_f64(&self.context, &format!("wavecode_{}_scaling", w_idx), 1.0);
            let smoothing = get_context_f64(&self.context, &format!("wavecode_{}_smoothing", w_idx), 0.0);
            let sep = get_context_f64(&self.context, &format!("wavecode_{}_sep", w_idx), 1.0) as usize;

            let mut wave_frame_vars = self.custom_wave_states[w_idx].clone();
            wave_frame_vars.insert("r".to_string(), Value::Float(w_r));
            wave_frame_vars.insert("g".to_string(), Value::Float(w_g));
            wave_frame_vars.insert("b".to_string(), Value::Float(w_b));
            wave_frame_vars.insert("a".to_string(), Value::Float(w_a));
            wave_frame_vars.insert("x".to_string(), Value::Float(w_x));
            wave_frame_vars.insert("y".to_string(), Value::Float(w_y));
            for i in 1..=8 {
                let t_name = format!("t{}", i);
                if !wave_frame_vars.contains_key(&t_name) {
                    wave_frame_vars.insert(t_name, Value::Float(self.custom_wave_t_vars[w_idx][i - 1]));
                }
            }

            {
                let mut wave_frame_ctx = VertexContext {
                    local_vars: &mut wave_frame_vars,
                    parent: &self.context,
                };

                for node in &self.custom_wave_per_frame_ast[w_idx] {
                    let _res: Result<Value, EvalexprError> = node.eval_with_context_mut(&mut wave_frame_ctx);
                }
            }

            self.custom_wave_states[w_idx] = wave_frame_vars.clone();

            let f_r = get_map_f64(&wave_frame_vars, "r", w_r);
            let f_g = get_map_f64(&wave_frame_vars, "g", w_g);
            let f_b = get_map_f64(&wave_frame_vars, "b", w_b);
            let f_a = get_map_f64(&wave_frame_vars, "a", w_a);
            for i in 1..=8 {
                self.custom_wave_t_vars[w_idx][i - 1] = get_map_f64(&wave_frame_vars, &format!("t{}", i), 0.0);
            }

            let mut smoothed_val = 0.0;

            let mut point_vars = HashMap::new();
            point_vars.insert("r".to_string(), Value::Float(f_r));
            point_vars.insert("g".to_string(), Value::Float(f_g));
            point_vars.insert("b".to_string(), Value::Float(f_b));
            point_vars.insert("a".to_string(), Value::Float(f_a));
            point_vars.insert("x".to_string(), Value::Float(w_x));
            point_vars.insert("y".to_string(), Value::Float(w_y));
            for k in 1..=8 {
                point_vars.insert(format!("t{}", k), Value::Float(self.custom_wave_t_vars[w_idx][k - 1]));
            }

            let mut wave_vertices = Vec::with_capacity(samples);

            for i in 0..samples {
                let sample_val = i as f64 / (samples.max(2) - 1) as f64;
                let audio_idx = ((sample_val * 511.0).round() as usize).clamp(0, 511);
                let raw_audio = if b_spectrum {
                    features.bins[audio_idx] as f64
                } else {
                    features.waveform[audio_idx] as f64
                };
                smoothed_val = smoothed_val * smoothing + raw_audio * (1.0 - smoothing);
                let audio_val = smoothed_val;

                let audio_idx2 = (audio_idx + sep).min(511);
                let raw_audio2 = if b_spectrum {
                    features.bins[audio_idx2] as f64
                } else {
                    features.waveform[audio_idx2] as f64
                };
                let audio_val2 = raw_audio2;

                point_vars.insert("sample".to_string(), Value::Float(sample_val));
                point_vars.insert("value1".to_string(), Value::Float(audio_val * scaling));
                point_vars.insert("value2".to_string(), Value::Float(audio_val2 * scaling));

                if b_spectrum {
                    point_vars.insert("x".to_string(), Value::Float(sample_val));
                    point_vars.insert("y".to_string(), Value::Float(0.5));
                } else {
                    point_vars.insert("x".to_string(), Value::Float(w_x));
                    point_vars.insert("y".to_string(), Value::Float(w_y));
                }

                {
                    let mut point_ctx = VertexContext {
                        local_vars: &mut point_vars,
                        parent: &self.context,
                    };

                    for node in &self.custom_wave_per_point_ast[w_idx] {
                        let _res: Result<Value, EvalexprError> = node.eval_with_context_mut(&mut point_ctx);
                    }
                }

                let px = get_map_f64(&point_vars, "x", w_x);
                let py = get_map_f64(&point_vars, "y", if b_spectrum { 0.5 } else { w_y });
                let pr = get_map_f64(&point_vars, "r", f_r);
                let pg = get_map_f64(&point_vars, "g", f_g);
                let pb = get_map_f64(&point_vars, "b", f_b);
                let pa = get_map_f64(&point_vars, "a", f_a);

                wave_vertices.push(GeometryVertex {
                    position: [(px * 2.0 - 1.0) as f32, (py * 2.0 - 1.0) as f32],
                    color: [pr as f32, pg as f32, pb as f32, pa as f32],
                });
            }

            if !wave_vertices.is_empty() {
                let pipeline_type = match (b_use_dots, b_additive) {
                    (true, true) => "point_additive",
                    (true, false) => "point",
                    (false, true) => "line_additive",
                    (false, false) => "line",
                }.to_string();

                let offset = out_vertices.len() as u32;
                let count = wave_vertices.len() as u32;
                out_vertices.extend(wave_vertices);

                let pt_name = pipeline_type.clone();
                out_draw_calls.push(DynamicDrawCall {
                    pipeline_type: pt_name.clone(),
                    vertex_offset: offset,
                    vertex_count: count,
                });

                if b_draw_thick && !b_use_dots {
                    out_draw_calls.push(DynamicDrawCall {
                        pipeline_type: pt_name,
                        vertex_offset: offset,
                        vertex_count: count,
                    });
                }
            }
        }

        // 3. Evaluate built-in wave
        let wave_a = get_context_f64(&self.context, "wave_a", 1.0);
        if wave_a > 0.0 {
            let wave_mode = get_context_f64(&self.context, "nwavemode", 0.0) as usize;
            let mut wave_r = get_context_f64(&self.context, "wave_r", 1.0);
            let mut wave_g = get_context_f64(&self.context, "wave_g", 0.0);
            let mut wave_b = get_context_f64(&self.context, "wave_b", 0.0);
            let wave_x = get_context_f64(&self.context, "wave_x", 0.5);
            let wave_y = get_context_f64(&self.context, "wave_y", 0.5);
            let wave_scale = get_context_f64(&self.context, "fwavescale", 1.0);
            let wave_mystery = get_context_f64(&self.context, "fwavenwaveparam", get_context_f64(&self.context, "wave_mystery", 0.0));
            let b_maximize = get_context_f64(&self.context, "bmaximizewavecolor", 1.0) != 0.0;
            let b_additive = get_context_f64(&self.context, "badditivewaves", get_context_f64(&self.context, "badditivewave", 0.0)) != 0.0;
            let b_dots = get_context_f64(&self.context, "bwaveusedots", 0.0) != 0.0;
            let b_wave_thick = get_context_f64(&self.context, "bwavethick", 0.0) != 0.0;
            let b_mod_alpha = get_context_f64(&self.context, "bmodwavealphabyvolume", 0.0) != 0.0;

            if b_maximize && wave_r == 0.0 && wave_g == 0.0 && wave_b == 0.0 {
                wave_r = get_context_f64(&self.context, "bass", 1.0);
                wave_g = get_context_f64(&self.context, "mid", 1.0);
                wave_b = get_context_f64(&self.context, "treble", 1.0);
            }

            let vol_factor = if b_mod_alpha {
                (features.bass_rel + features.mid_rel + features.treble_rel) as f64 * 0.33
            } else {
                1.0
            };
            let final_alpha = (wave_a * vol_factor).clamp(0.0, 1.0) as f32;

            let max_comp = wave_r.max(wave_g).max(wave_b);
            let (cr, cg, cb) = if b_maximize && max_comp > 0.0 {
                let scale = 1.0 / max_comp;
                ((wave_r * scale) as f32, (wave_g * scale) as f32, (wave_b * scale) as f32)
            } else {
                (wave_r as f32, wave_g as f32, wave_b as f32)
            };

            let samples = 512;
            let mut wave_vertices = Vec::with_capacity(samples);

            let is_double_helix = wave_mode == 7;
            let vertex_count = if is_double_helix { samples * 2 } else { samples };

            for i in 0..vertex_count {
                let is_right_channel = is_double_helix && (i % 2 == 1);
                let sample_idx = i / (if is_double_helix { 2 } else { 1 });
                let sample_val = sample_idx as f64 / (samples.max(2) - 1) as f64;

                let audio_val = features.waveform[sample_idx.min(511)] as f64;

                let mut px = wave_x;
                let mut py = wave_y;

                match wave_mode {
                    0 => {
                        let angle = sample_val * std::f64::consts::PI * 2.0 + wave_mystery;
                        let radius = 0.2 + audio_val * 0.3 * wave_scale;
                        px += angle.cos() * radius * aspectx;
                        py += angle.sin() * radius * aspecty;
                    }
                    1 => {
                        px = sample_val;
                        py = wave_y + audio_val * 0.3 * wave_scale;
                    }
                    2 => {
                        let angle = sample_val * std::f64::consts::PI * 8.0 + wave_mystery;
                        let radius = sample_val * 0.4 + audio_val * 0.15 * wave_scale;
                        px += angle.cos() * radius * aspectx;
                        py += angle.sin() * radius * aspecty;
                    }
                    3 => {
                        let noise_x = ((sample_val * 12345.456 + wave_mystery * 100.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                        let noise_y = ((sample_val * 67890.123 + wave_mystery * 50.0 + 1.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                        let jitter = 0.1 + audio_val.abs() * 0.3 * wave_scale;
                        px = (wave_x - 0.5 + (noise_x - 0.5) * jitter * 2.0).clamp(0.0, 1.0);
                        py = (wave_y - 0.5 + (noise_y - 0.5) * jitter * 2.0).clamp(0.0, 1.0);
                    }
                    4 => {
                        let beat_strength = audio_val.abs() * 2.0 * wave_scale;
                        let angle = sample_val * std::f64::consts::PI * 2.0 + wave_mystery;
                        let radius = 0.02 + beat_strength * 0.02;
                        px += angle.cos() * radius * aspectx;
                        py += angle.sin() * radius * aspecty;
                    }
                    5 => {
                        px = sample_val;
                        let deflection = audio_val * 0.3 * wave_scale;
                        py = if audio_val >= 0.0 {
                            wave_y - deflection
                        } else {
                            wave_y + deflection
                        };
                    }
                    6 => {
                        px = sample_val;
                        py = wave_y + audio_val * 0.3 * wave_scale;
                    }
                    7 => {
                        let channel_offset = if is_right_channel { std::f64::consts::PI } else { 0.0 };
                        let angle = sample_val * std::f64::consts::PI * 2.0 + channel_offset + wave_mystery;
                        let radius = 0.25 + audio_val * 0.2 * wave_scale;
                        px += angle.cos() * radius * aspectx;
                        py += angle.sin() * radius * aspecty;
                    }
                    _ => {
                        px = sample_val;
                        py = wave_y + audio_val * 0.2 * wave_scale;
                    }
                }

                wave_vertices.push(GeometryVertex {
                    position: [(px * 2.0 - 1.0) as f32, (py * 2.0 - 1.0) as f32],
                    color: [cr, cg, cb, final_alpha],
                });
            }

            if !wave_vertices.is_empty() {
                let pipeline_type = match (b_dots, b_additive) {
                    (true, true) => "point_additive",
                    (true, false) => "point",
                    (false, true) => "line_additive",
                    (false, false) => "line",
                }.to_string();

                let offset = out_vertices.len() as u32;
                let count = wave_vertices.len() as u32;
                out_vertices.extend(wave_vertices);

                let pt_builtin = pipeline_type.clone();
                out_draw_calls.push(DynamicDrawCall {
                    pipeline_type: pt_builtin.clone(),
                    vertex_offset: offset,
                    vertex_count: count,
                });

                if b_wave_thick && !b_dots {
                    out_draw_calls.push(DynamicDrawCall {
                        pipeline_type: pt_builtin,
                        vertex_offset: offset,
                        vertex_count: count,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_math_engine_basic() {
        let per_frame = vec![
            "q1 = 5.0".to_string(),
            "q2 = q1 * 2.0".to_string(),
            "rot = 0.05 * sin(time)".to_string(),
        ];
        let mut initial = HashMap::new();
        initial.insert("zoom".to_string(), 1.05);

        let empty_arr = [vec![], vec![], vec![], vec![]];
        let mut engine = MathEngine::new(&[], &per_frame, &[], &empty_arr, &empty_arr, &empty_arr, &empty_arr, &empty_arr, initial);
        let features = crate::fft::features::AudioFeatures::default();
        engine.run_per_frame(&features, 2.0, 0.016, (800, 600));

        let q_vals = engine.get_q_values();
        assert_eq!(q_vals[0], 5.0);
        assert_eq!(q_vals[1], 10.0);

        let zoom_val = engine.context.get_value("zoom").unwrap().as_float().unwrap();
        assert!((zoom_val - 1.05).abs() < 1e-6);
    }

    #[test]
    fn test_math_engine_aspect_scaling() {
        let per_vertex = vec![
            "zoom = rad * 2.0".to_string(),
        ];
        let mut initial = HashMap::new();
        initial.insert("zoom".to_string(), 1.0);

        let empty_arr = [vec![], vec![], vec![], vec![]];
        let mut engine = MathEngine::new(&[], &[], &per_vertex, &empty_arr, &empty_arr, &empty_arr, &empty_arr, &empty_arr, initial);
        let features = crate::fft::features::AudioFeatures::default();
        // With a resolution of 800x600, aspectx should be 0.75, aspecty 1.0.
        engine.run_per_frame(&features, 2.0, 0.016, (800, 600));

        let aspectx = engine.context.get_value("aspectx").unwrap().as_float().unwrap();
        let aspecty = engine.context.get_value("aspecty").unwrap().as_float().unwrap();
        assert!((aspectx - 0.75).abs() < 1e-6);
        assert!((aspecty - 1.0).abs() < 1e-6);

        let pixelsx = engine.context.get_value("pixelsx").unwrap().as_float().unwrap();
        let pixelsy = engine.context.get_value("pixelsy").unwrap().as_float().unwrap();
        assert!((pixelsx - 1440.0).abs() < 1e-6);
        assert!((pixelsy - 1080.0).abs() < 1e-6);

        let mesh = engine.generate_warp_mesh(4, 4);
        assert!(!mesh.is_empty());
    }

    #[test]
    fn test_custom_wave_scaling() {
        let mut initial = HashMap::new();
        initial.insert("wavecode_0_enabled".to_string(), 1.0);
        initial.insert("wavecode_0_scaling".to_string(), 0.5);
        initial.insert("wavecode_0_r".to_string(), 0.1);
        initial.insert("wavecode_0_g".to_string(), 0.2);
        initial.insert("wavecode_0_b".to_string(), 0.3);
        initial.insert("wavecode_0_a".to_string(), 0.4);

        let custom_wave_init = [vec![], vec![], vec![], vec![]];
        let custom_wave_per_frame = [vec![], vec![], vec![], vec![]];
        let custom_wave_per_point = [
            vec!["x = x + value1".to_string()],
            vec![],
            vec![],
            vec![],
        ];

        let mut engine = MathEngine::new(
            &[],
            &[],
            &[],
            &custom_wave_init,
            &custom_wave_per_frame,
            &custom_wave_per_point,
            &[vec![], vec![], vec![], vec![]],
            &[vec![], vec![], vec![], vec![]],
            initial,
        );

        let mut features = crate::fft::features::AudioFeatures::default();
        features.waveform = [0.8f32; 512];

        let mut vertices = Vec::new();
        let mut draw_calls = Vec::new();
        engine.evaluate_custom_geometry(&features, &mut vertices, &mut draw_calls);

        assert!(!vertices.is_empty());
        let first_x = vertices[0].position[0];
        assert!((first_x - 0.8).abs() < 1e-6);

        assert!((vertices[0].color[0] - 0.1).abs() < 1e-6);
        assert!((vertices[0].color[1] - 0.2).abs() < 1e-6);
        assert!((vertices[0].color[2] - 0.3).abs() < 1e-6);
        assert!((vertices[0].color[3] - 0.4).abs() < 1e-6);
    }

    #[test]
    fn test_case_insensitive_and_buffers_and_persistence() {
        // 1. Test case-insensitivity: equation has uppercase characters
        let per_frame = vec![
            "Q1 = 42.0".to_string(),
            "megabuf(5) = Q1 * 2.0".to_string(),
            "gmegabuf(10) = 99.9".to_string(),
        ];
        
        let empty_arr = [vec![], vec![], vec![], vec![]];
        let mut engine = MathEngine::new(
            &[],
            &per_frame,
            &[],
            &empty_arr,
            &empty_arr,
            &empty_arr,
            &empty_arr,
            &empty_arr,
            HashMap::new(),
        );
        let features = crate::fft::features::AudioFeatures::default();
        engine.run_per_frame(&features, 1.0, 0.016, (800, 600));

        // Q1 (as lowercase q1) should be 42.0
        let q1_val = engine.get_q_values()[0];
        assert_eq!(q1_val, 42.0);

        // Test buffer read using context
        let val_megabuf = engine.context.call_function("read_megabuf", &Value::Float(5.0)).unwrap();
        assert_eq!(val_megabuf.as_float().unwrap(), 84.0);

        let val_gmegabuf = engine.context.call_function("read_gmegabuf", &Value::Float(10.0)).unwrap();
        assert_eq!(val_gmegabuf.as_float().unwrap(), 99.9);

        // 2. Test persistent state in custom waves and shapes
        // We'll define a custom wave with state modification
        let mut initial = HashMap::new();
        initial.insert("wavecode_0_enabled".to_string(), 1.0);
        initial.insert("shapecode_0_enabled".to_string(), 1.0);

        let custom_wave_init = [
            vec!["my_state = 10.0".to_string()],
            vec![],
            vec![],
            vec![],
        ];
        let custom_wave_per_frame = [
            vec!["my_state = my_state + 5.0".to_string(), "t1 = my_state".to_string()],
            vec![],
            vec![],
            vec![],
        ];
        
        let custom_shape_init = [
            vec!["my_shape_state = 100.0".to_string()],
            vec![],
            vec![],
            vec![],
        ];
        let custom_shape_per_frame = [
            vec!["my_shape_state = my_shape_state + 20.0; x = my_shape_state / 1000.0".to_string()],
            vec![],
            vec![],
            vec![],
        ];

        let mut engine_pers = MathEngine::new(
            &[],
            &[],
            &[],
            &custom_wave_init,
            &custom_wave_per_frame,
            &[vec![], vec![], vec![], vec![]], // per point
            &custom_shape_init,
            &custom_shape_per_frame,
            initial,
        );

        // First frame
        let mut vertices = Vec::new();
        let mut draw_calls = Vec::new();
        engine_pers.run_per_frame(&features, 1.0, 0.016, (800, 600));
        engine_pers.evaluate_custom_geometry(&features, &mut vertices, &mut draw_calls);

        // Wave state: init(10.0) + 5.0 = 15.0. t1 = 15.0
        assert_eq!(engine_pers.custom_wave_t_vars[0][0], 15.0);

        // Shape state: init(100.0) + 20.0 = 120.0. x = 0.12
        assert_eq!(engine_pers.custom_shape_states[0][0].get("my_shape_state").unwrap().as_float().unwrap(), 120.0);

        // Second frame
        vertices.clear();
        draw_calls.clear();
        engine_pers.run_per_frame(&features, 2.0, 0.016, (800, 600));
        engine_pers.evaluate_custom_geometry(&features, &mut vertices, &mut draw_calls);

        // Wave state: 15.0 + 5.0 = 20.0. t1 = 20.0
        assert_eq!(engine_pers.custom_wave_t_vars[0][0], 20.0);

        // Shape state: 120.0 + 20.0 = 140.0. x = 0.14
        assert_eq!(engine_pers.custom_shape_states[0][0].get("my_shape_state").unwrap().as_float().unwrap(), 140.0);
    }
}


struct VertexContext<'a, 'b> {
    local_vars: &'b mut HashMap<String, Value>,
    parent: &'a HashMapContext,
}

impl<'a, 'b> Context for VertexContext<'a, 'b> {
    fn get_value(&self, identifier: &str) -> Option<&Value> {
        self.local_vars.get(identifier).or_else(|| self.parent.get_value(identifier))
    }

    fn call_function(&self, identifier: &str, argument: &Value) -> Result<Value, EvalexprError> {
        self.parent.call_function(identifier, argument)
    }
}

impl<'a, 'b> ContextWithMutableVariables for VertexContext<'a, 'b> {
    fn set_value(&mut self, identifier: String, value: Value) -> Result<(), EvalexprError> {
        self.local_vars.insert(identifier, value);
        Ok(())
    }
}
