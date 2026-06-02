use evalexpr::*;
use std::collections::HashMap;

pub fn val_to_f64(v: &Value) -> Result<f64, EvalexprError> {
    if let Ok(f) = v.as_float() {
        Ok(f)
    } else if let Ok(i) = v.as_int() {
        Ok(i as f64)
    } else {
        Err(EvalexprError::expected_number(v.clone()))
    }
}

pub fn get_args(v: &Value) -> Vec<Value> {
    match v {
        Value::Tuple(vec) => vec.clone(),
        other => vec![other.clone()],
    }
}

pub fn get_context_f64<C: Context + ?Sized>(context: &C, name: &str, default: f64) -> f64 {
    context.get_value(name).and_then(|v| val_to_f64(v).ok()).unwrap_or(default)
}

pub fn get_map_f64(map: &HashMap<String, Value>, name: &str, default: f64) -> f64 {
    map.get(name).and_then(|v| val_to_f64(v).ok()).unwrap_or(default)
}

pub fn add_fn_1<F>(context: &mut HashMapContext, name: &str, f: F)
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

pub fn add_fn_2<F>(context: &mut HashMapContext, name: &str, f: F)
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

pub fn create_math_context() -> HashMapContext {
    let mut context = HashMapContext::new();

    // Predefine standard math constants
    let _ = context.set_value("pi".into(), Value::Float(std::f64::consts::PI));
    let _ = context.set_value("$pi".into(), Value::Float(std::f64::consts::PI));
    let _ = context.set_value("e".into(), Value::Float(std::f64::consts::E));
    let _ = context.set_value("$e".into(), Value::Float(std::f64::consts::E));
    let _ = context.set_value("phi".into(), Value::Float(1.618033988749895));
    let _ = context.set_value("$phi".into(), Value::Float(1.618033988749895));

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

    add_fn_2(&mut context, "mod", |a, b| {
        let b_int = b.round() as i64;
        if b_int == 0 {
            0.0
        } else {
            (a.round() as i64 % b_int) as f64
        }
    });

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
