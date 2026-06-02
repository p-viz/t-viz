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

    // Bitwise / boolean operators (project-m parity).
    // Arguments are rounded to i64 before the operation; non-zero is treated as 1
    // for boolean contexts (bnot), mirroring project-m's int-coercing semantics.
    add_fn_1(&mut context, "bnot", |x| (!(x.round() as i64)) as f64);
    add_fn_2(&mut context, "bor", |a, b| ((a.round() as i64) | (b.round() as i64)) as f64);
    add_fn_2(&mut context, "band", |a, b| ((a.round() as i64) & (b.round() as i64)) as f64);
    add_fn_2(&mut context, "shr", |x, n| ((x.round() as i64) >> (n.round() as i64).max(0)) as f64);
    add_fn_2(&mut context, "shl", |x, n| ((x.round() as i64) << (n.round() as i64).max(0)) as f64);
    add_fn_1(&mut context, "b2n", |x| if x > 0.0 { 1.0 } else { 0.0 });
    add_fn_1(&mut context, "inv", |x| if x.abs() < 1e-12 { 0.0 } else { 1.0 / x });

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
    // NOTE: project-m's loop() iterates the body `count` times. The evalexpr-based
    // expression engine evaluates each function call once and there is no way to
    // re-enter the parent AST body from here, so this currently evaluates the body
    // exactly once. Presets that rely on loop() for accumulation (e.g. counter
    // chains) will not see iteration effects; falling back to a no-op preserves
    // the existing project-m-compatible behavior of executing the body a single
    // time rather than zero times.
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

    // while(cond, body) — same limitation as loop(). Body is evaluated once.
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

#[cfg(test)]
mod tests {
    use super::*;
    use evalexpr::EvalexprError;

    fn eval_to_f64(expr: &str) -> Result<f64, EvalexprError> {
        let ctx = create_math_context();
        let v = evalexpr::eval_with_context(expr, &ctx)?;
        val_to_f64(&v)
    }

    #[test]
    fn test_bitwise_bnot() {
        // bnot: int coercion, bitwise NOT
        assert_eq!(eval_to_f64("bnot(0)").unwrap(), -1.0);
        assert_eq!(eval_to_f64("bnot(1)").unwrap(), -2.0);
        assert_eq!(eval_to_f64("bnot(2)").unwrap(), -3.0);
        assert_eq!(eval_to_f64("bnot(-1)").unwrap(), 0.0);
    }

    #[test]
    fn test_bitwise_bor_band() {
        // bor: bitwise OR
        assert_eq!(eval_to_f64("bor(12, 10)").unwrap(), 14.0);
        assert_eq!(eval_to_f64("bor(1, 2)").unwrap(), 3.0);
        assert_eq!(eval_to_f64("bor(0, 0)").unwrap(), 0.0);
        // band: bitwise AND
        assert_eq!(eval_to_f64("band(12, 10)").unwrap(), 8.0);
        assert_eq!(eval_to_f64("band(3, 1)").unwrap(), 1.0);
    }

    #[test]
    fn test_bitwise_shifts() {
        // shr: arithmetic shift right (n < 0 yields identity)
        assert_eq!(eval_to_f64("shr(16, 2)").unwrap(), 4.0);
        assert_eq!(eval_to_f64("shr(0, 4)").unwrap(), 0.0);
        // shl: shift left
        assert_eq!(eval_to_f64("shl(3, 2)").unwrap(), 12.0);
        assert_eq!(eval_to_f64("shl(1, 10)").unwrap(), 1024.0);
    }

    #[test]
    fn test_b2n_and_inv() {
        // b2n: bool -> 0/1 (positive is 1, otherwise 0 — project-m parity)
        assert_eq!(eval_to_f64("b2n(1)").unwrap(), 1.0);
        assert_eq!(eval_to_f64("b2n(0)").unwrap(), 0.0);
        assert_eq!(eval_to_f64("b2n(-3.7)").unwrap(), 0.0);
        // inv: 1/x with safe-zero
        assert!((eval_to_f64("inv(4)").unwrap() - 0.25).abs() < 1e-9);
        assert_eq!(eval_to_f64("inv(0)").unwrap(), 0.0);
    }
}
