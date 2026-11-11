//! `math`: the functions of real numbers Python programs reach for.

use crate::library::helpers::{Outcome, arg, fail, float, integer, native};
use crate::library::modules::module_of;
use uast_eval::{Arguments, ErrorKind, Interpreter, Map, Value};

/// A function of one float giving a float.
fn unary(name: &'static str, f: fn(f64) -> f64) -> (&'static str, Value) {
    (
        name,
        native(name, move |i, a| {
            let x = arg(i, &a, 0, "x")?;
            let x = float(i, &x)?;
            let y = f(x);
            if y.is_nan() && !x.is_nan() {
                return Err(fail(i, ErrorKind::Value, "math domain error"));
            }
            Ok(Value::Float(y))
        }),
    )
}

/// A function of one float giving a bool.
fn test(name: &'static str, f: fn(f64) -> bool) -> (&'static str, Value) {
    (
        name,
        native(name, move |i, a| {
            let x = arg(i, &a, 0, "x")?;
            Ok(Value::Bool(f(float(i, &x)?)))
        }),
    )
}

/// The integer `x` rounds to by `f`, kept as it is when it already is one.
fn rounding(name: &'static str, f: fn(f64) -> f64) -> (&'static str, Value) {
    (
        name,
        native(name, move |i, a| {
            let x = arg(i, &a, 0, "x")?;
            match x {
                Value::Int(n) => Ok(Value::Int(n)),
                Value::Bool(b) => Ok(Value::Int(b.into())),
                other => {
                    let x = float(i, &other)?;
                    if !x.is_finite() {
                        return Err(fail(
                            i,
                            ErrorKind::Overflow,
                            "cannot convert float infinity or NaN to integer",
                        ));
                    }
                    Ok(Value::Int(f(x) as i128))
                }
            }
        }),
    )
}

fn two(i: &mut Interpreter, a: &Arguments) -> Result<(f64, f64), uast_eval::Exception> {
    let x = arg(i, a, 0, "x")?;
    let y = arg(i, a, 1, "y")?;
    Ok((float(i, &x)?, float(i, &y)?))
}

fn log(i: &mut Interpreter, a: Arguments) -> Outcome {
    let x = arg(i, &a, 0, "x")?;
    let x = float(i, &x)?;
    if x <= 0.0 {
        return Err(fail(i, ErrorKind::Value, "math domain error"));
    }
    match a.positional.get(1) {
        Some(base) => {
            let base = float(i, base)?;
            Ok(Value::Float(x.ln() / base.ln()))
        }
        None => Ok(Value::Float(x.ln())),
    }
}

fn gcd(i: &mut Interpreter, a: Arguments) -> Outcome {
    let mut g: i128 = 0;
    for v in &a.positional {
        let mut n = integer(i, v)?.abs();
        while n != 0 {
            (g, n) = (n, g % n);
        }
    }
    Ok(Value::Int(g))
}

fn factorial(i: &mut Interpreter, a: Arguments) -> Outcome {
    let n = arg(i, &a, 0, "n")?;
    let n = integer(i, &n)?;
    if n < 0 {
        return Err(fail(
            i,
            ErrorKind::Value,
            "factorial() not defined for negative values",
        ));
    }
    let mut product: i128 = 1;
    for k in 2..=n {
        product = product
            .checked_mul(k)
            .ok_or_else(|| fail(i, ErrorKind::Overflow, "factorial() result too large"))?;
    }
    Ok(Value::Int(product))
}

fn isclose(i: &mut Interpreter, a: Arguments) -> Outcome {
    let (x, y) = two(i, &a)?;
    let rel = match a.keyword("rel_tol") {
        Some(v) => float(i, v)?,
        None => 1e-9,
    };
    let abs = match a.keyword("abs_tol") {
        Some(v) => float(i, v)?,
        None => 0.0,
    };
    Ok(Value::Bool(
        x == y || (x - y).abs() <= (rel * x.abs().max(y.abs())).max(abs),
    ))
}

fn sum_of(i: &mut Interpreter, a: Arguments, product: bool) -> Outcome {
    let iterable = arg(i, &a, 0, "iterable")?;
    let mut total = match a.keyword("start") {
        Some(v) => v.clone(),
        None => Value::Int(i128::from(product)),
    };
    let op = if product {
        uast_semantic::BinaryOp::Multiply
    } else {
        uast_semantic::BinaryOp::Add
    };
    for element in i.elements(&iterable)? {
        total = i.binary(op, &total, &element)?;
    }
    if !product {
        total = Value::Float(float(i, &total)?);
    }
    Ok(total)
}

pub(crate) fn math() -> Map {
    use std::f64::consts;
    let mut members = vec![
        ("pi", Value::Float(consts::PI)),
        ("e", Value::Float(consts::E)),
        ("tau", Value::Float(consts::TAU)),
        ("inf", Value::Float(f64::INFINITY)),
        ("nan", Value::Float(f64::NAN)),
        unary("sqrt", f64::sqrt),
        unary("exp", f64::exp),
        unary("log2", f64::log2),
        unary("log10", f64::log10),
        unary("log1p", f64::ln_1p),
        unary("fabs", f64::abs),
        unary("sin", f64::sin),
        unary("cos", f64::cos),
        unary("tan", f64::tan),
        unary("asin", f64::asin),
        unary("acos", f64::acos),
        unary("atan", f64::atan),
        unary("sinh", f64::sinh),
        unary("cosh", f64::cosh),
        unary("tanh", f64::tanh),
        unary("degrees", f64::to_degrees),
        unary("radians", f64::to_radians),
        test("isnan", f64::is_nan),
        test("isinf", f64::is_infinite),
        test("isfinite", f64::is_finite),
        rounding("floor", f64::floor),
        rounding("ceil", f64::ceil),
        rounding("trunc", f64::trunc),
        ("log", native("log", log)),
        ("gcd", native("gcd", gcd)),
        ("factorial", native("factorial", factorial)),
        ("isclose", native("isclose", isclose)),
        ("fsum", native("fsum", |i, a| sum_of(i, a, false))),
        ("prod", native("prod", |i, a| sum_of(i, a, true))),
    ];
    for (name, f) in [
        ("pow", f64::powf as fn(f64, f64) -> f64),
        ("atan2", f64::atan2),
        ("copysign", f64::copysign),
        ("fmod", |x: f64, y: f64| x % y),
        ("hypot", f64::hypot),
    ] {
        members.push((
            name,
            native(name, move |i, a| {
                let (x, y) = two(i, &a)?;
                Ok(Value::Float(f(x, y)))
            }),
        ));
    }
    module_of("math", members)
}
