//! The `json` module, through rython's `stdpython` encoder and decoder.

use crate::library::builtins::raise;
use crate::library::format::py_str;
use crate::library::helpers::{Outcome, arg, integer, native, opt, text};
use crate::library::modules::module_of;
use stdpython::stdlib::json::{JSONDecoder, JSONEncoder, JSONValue};
use uast_eval::{Arguments, Exception, Interpreter, Map, Value};

pub(crate) fn module() -> Map {
    module_of(
        "json",
        vec![
            (
                "loads",
                native("loads", |i, a| {
                    let s = arg(i, &a, 0, "s")?;
                    let s = text(i, &s)?;
                    load(i, &s)
                }),
            ),
            (
                "load",
                native("load", |i, a| {
                    let f = arg(i, &a, 0, "fp")?;
                    let read = i.member(&f, "read")?;
                    let s = i.call(&read, Arguments::default())?;
                    let s = text(i, &s)?;
                    load(i, &s)
                }),
            ),
            (
                "dumps",
                native("dumps", |i, a| {
                    let v = arg(i, &a, 0, "obj")?;
                    Ok(Value::str(dump(i, &v, &a, 1)?))
                }),
            ),
            (
                "dump",
                native("dump", |i, a| {
                    let v = arg(i, &a, 0, "obj")?;
                    let f = arg(i, &a, 1, "fp")?;
                    let s = dump(i, &v, &a, 2)?;
                    let write = i.member(&f, "write")?;
                    i.call(&write, Arguments::new(vec![Value::str(s)]))?;
                    Ok(Value::None)
                }),
            ),
            ("JSONDecodeError", Value::None),
        ],
    )
}

fn load(i: &mut Interpreter, s: &str) -> Outcome {
    match JSONDecoder::new().decode(s) {
        Ok(v) => Ok(from_json(v)),
        Err(e) => Err(raise(i, "ValueError", vec![Value::str(e.message)])),
    }
}

fn from_json(v: JSONValue) -> Value {
    match v {
        JSONValue::Null => Value::None,
        JSONValue::Bool(b) => Value::Bool(b),
        JSONValue::Int(n) => Value::Int(n.into()),
        JSONValue::BigInt(digits) => match digits.parse::<i128>() {
            Ok(n) => Value::Int(n),
            Err(_) => Value::Float(digits.parse().unwrap_or(f64::INFINITY)),
        },
        JSONValue::Float(f) => Value::Float(f),
        JSONValue::String(s) => Value::str(s),
        JSONValue::Array(items) => Value::list(items.into_iter().map(from_json).collect()),
        JSONValue::Object(entries) => {
            let mut m = Map::new();
            for (k, v) in entries.iter() {
                m.insert_str(k, from_json(v.clone()));
            }
            Value::map(m)
        }
    }
}

fn to_json(i: &mut Interpreter, v: &Value, sort_keys: bool) -> Result<JSONValue, Exception> {
    Ok(match v {
        Value::None => JSONValue::Null,
        Value::Bool(b) => JSONValue::Bool(*b),
        Value::Int(n) => match i64::try_from(*n) {
            Ok(n) => JSONValue::Int(n),
            Err(_) => JSONValue::BigInt(n.to_string()),
        },
        Value::Float(f) => JSONValue::Float(*f),
        Value::Str(s) => JSONValue::String(s.to_string()),
        Value::List(_) | Value::Tuple(_) => {
            let mut out = vec![];
            for e in i.elements(v)? {
                out.push(to_json(i, &e, sort_keys)?);
            }
            JSONValue::Array(out)
        }
        Value::Map(m) => {
            let mut entries: Vec<(Value, Value)> = m
                .borrow()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let mut keyed = vec![];
            for (k, v) in entries.drain(..) {
                let key = match &k {
                    Value::Str(s) => s.to_string(),
                    Value::Bool(true) => "true".into(),
                    Value::Bool(false) => "false".into(),
                    Value::None => "null".into(),
                    other => py_str(i, other)?,
                };
                keyed.push((key, v));
            }
            if sort_keys {
                keyed.sort_by(|a, b| a.0.cmp(&b.0));
            }
            let mut out = stdpython::PyDict::new();
            for (k, v) in keyed {
                let v = to_json(i, &v, sort_keys)?;
                out.insert(k, v);
            }
            JSONValue::Object(out)
        }
        other => {
            let shown = crate::library::format::py_repr(i, other)?;
            return Err(raise(
                i,
                "TypeError",
                vec![Value::str(format!(
                    "Object of type {} is not JSON serializable: {shown}",
                    other.kind_name()
                ))],
            ));
        }
    })
}

fn dump(i: &mut Interpreter, v: &Value, a: &Arguments, at: usize) -> Result<String, Exception> {
    let sort_keys = a.keyword("sort_keys").is_some_and(Value::truthy);
    let indent = match opt(a, at + 4, "indent") {
        Some(Value::Str(s)) => Some(s.len()),
        Some(n) => Some(integer(i, &n)?.max(0) as usize),
        None => None,
    };
    let separators = match a.keyword("separators") {
        Some(Value::Tuple(t)) if t.len() == 2 => Some((py_str(i, &t[0])?, py_str(i, &t[1])?)),
        _ => None,
    };
    let ensure_ascii = a.keyword("ensure_ascii").is_none_or(Value::truthy);
    let json = to_json(i, v, sort_keys)?;
    let encoder = JSONEncoder::with_options(
        false,
        ensure_ascii,
        true,
        true,
        sort_keys,
        indent,
        separators,
    );
    Ok(encoder.encode(&json))
}
