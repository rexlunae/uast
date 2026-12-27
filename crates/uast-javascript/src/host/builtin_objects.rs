use super::display::display;
use super::json;
use super::json_parser;
use super::values::{number_of, to_string};
use uast_eval::{ErrorKind, Map, Native, Value};

pub(crate) fn console() -> Value {
    let mut console = Map::new();
    for method in ["log", "info", "warn", "error"] {
        let native = Native::value(method, |i, a| {
            let line = a
                .positional
                .iter()
                .map(display)
                .collect::<Vec<_>>()
                .join(" ");
            i.host().print(&line);
            Ok(Value::None)
        });
        console.insert_str(method, native);
    }
    Value::map(console)
}

pub(crate) fn math() -> Value {
    let mut math = Map::new();
    math.insert_str("PI", Value::Float(std::f64::consts::PI));
    math.insert_str("E", Value::Float(std::f64::consts::E));
    for (name, function) in [
        ("abs", f64::abs as fn(f64) -> f64),
        ("floor", f64::floor),
        ("ceil", f64::ceil),
        ("round", f64::round),
        ("trunc", f64::trunc),
        ("sqrt", f64::sqrt),
        ("sin", f64::sin),
        ("cos", f64::cos),
        ("tan", f64::tan),
    ] {
        math.insert_str(
            name,
            Native::value(name, move |_, a| {
                let value = a.positional.first().and_then(number_of).unwrap_or(f64::NAN);
                Ok(Value::Float(function(value)))
            }),
        );
    }
    math.insert_str(
        "pow",
        Native::value("pow", |_, a| {
            let base = a.positional.first().and_then(number_of).unwrap_or(f64::NAN);
            let exponent = a.positional.get(1).and_then(number_of).unwrap_or(f64::NAN);
            Ok(Value::Float(base.powf(exponent)))
        }),
    );
    for (name, most) in [("max", true), ("min", false)] {
        math.insert_str(
            name,
            Native::value(name, move |_, a| {
                let mut values = a.positional.iter().filter_map(number_of);
                let Some(first) = values.next() else {
                    return Ok(Value::Float(if most {
                        f64::NEG_INFINITY
                    } else {
                        f64::INFINITY
                    }));
                };
                let result = values.fold(first, |best, value| {
                    if most {
                        best.max(value)
                    } else {
                        best.min(value)
                    }
                });
                Ok(Value::Float(result))
            }),
        );
    }
    Value::map(math)
}

pub(crate) fn json() -> Value {
    let mut object = Map::new();
    object.insert_str(
        "stringify",
        Native::value("stringify", |i, a| {
            let value = a.positional.first().cloned().unwrap_or(Value::None);
            let text =
                json::stringify(&value).map_err(|message| i.error(ErrorKind::Type, &message))?;
            Ok(Value::str(text))
        }),
    );
    object.insert_str(
        "parse",
        Native::value("parse", |i, a| {
            let text = a.positional.first().map(to_string).unwrap_or_default();
            json_parser::parse(&text).map_err(|message| i.error(ErrorKind::Runtime, &message))
        }),
    );
    Value::map(object)
}
