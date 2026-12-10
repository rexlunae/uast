//! The `json` module, through rython's `stdpython` encoder and decoder.

use crate::library::builtins::raise;
use crate::library::exception_class::ExceptionClass;
use crate::library::helpers::{Outcome, arg, native, text};
use crate::library::json_encode::dump;
use crate::library::modules::module_of;
use stdpython::stdlib::json::{JSONDecoder, JSONValue};
use uast_eval::{Arguments, Exception, Interpreter, Map, Value};

/// The functions under `json` (lib/json.py), which adds the encoder and
/// decoder classes and the error.
pub(crate) fn module() -> Map {
    module_of(
        "_json",
        vec![
            (
                "loads",
                native("loads", |i, a| {
                    let s = arg(i, &a, 0, "s")?;
                    let s = text(i, &s)?;
                    load(i, &s, &a)
                }),
            ),
            (
                "load",
                native("load", |i, a| {
                    let f = arg(i, &a, 0, "fp")?;
                    let read = i.member(&f, "read")?;
                    let s = i.call(&read, Arguments::default())?;
                    let s = text(i, &s)?;
                    load(i, &s, &a)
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
        ],
    )
}

/// What `loads` gives each JSON object to, when given: `object_pairs_hook`
/// its key and value pairs, or `object_hook` the dict.
struct Hooks {
    pairs: Option<Value>,
    object: Option<Value>,
}

fn load(i: &mut Interpreter, s: &str, a: &Arguments) -> Outcome {
    let hook = |name: &str| {
        a.keyword(name)
            .filter(|v| !matches!(v, Value::None))
            .cloned()
    };
    let hooks = Hooks {
        pairs: hook("object_pairs_hook"),
        object: hook("object_hook"),
    };
    // The native decoder takes a control character inside a string, which
    // strict JSON (and CPython) refuses; such a document goes to the
    // error below, and json.py then has CPython's decoder say where.
    let decoded = if control_in_string(s) {
        Err(stdpython::value_error("Invalid control character"))
    } else {
        JSONDecoder::new().decode(s)
    };
    match decoded {
        Ok(v) => from_json(i, v, &hooks),
        // json.JSONDecodeError, a ValueError, when json is there to give it.
        Err(e) => {
            let error = i
                .import("json")
                .ok()
                .and_then(|json| i.member(&json, "JSONDecodeError").ok());
            match error {
                Some(class) => {
                    let args = vec![Value::str(e.message), Value::str(s), Value::Int(0)];
                    let value = i.call(&class, Arguments::new(args))?;
                    Err(Exception::raised(value))
                }
                None => Err(raise(
                    i,
                    ExceptionClass::ValueError,
                    vec![Value::str(e.message)],
                )),
            }
        }
    }
}

/// Whether a character below U+0020 stands inside a string of the JSON
/// text `s`.
fn control_in_string(s: &str) -> bool {
    let mut inside = false;
    let mut escaped = false;
    for c in s.chars() {
        if !inside {
            inside = c == '"';
        } else if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            inside = false;
        } else if c < ' ' {
            return true;
        }
    }
    false
}

fn from_json(i: &mut Interpreter, v: JSONValue, hooks: &Hooks) -> Outcome {
    Ok(match v {
        JSONValue::Null => Value::None,
        JSONValue::Bool(b) => Value::Bool(b),
        JSONValue::Int(n) => Value::Int(n.into()),
        JSONValue::BigInt(digits) => match digits.parse::<i128>() {
            Ok(n) => Value::Int(n),
            Err(_) => Value::Float(digits.parse().unwrap_or(f64::INFINITY)),
        },
        JSONValue::Float(f) => Value::Float(f),
        JSONValue::String(s) => Value::str(s),
        JSONValue::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(from_json(i, item, hooks)?);
            }
            Value::list(out)
        }
        JSONValue::Object(entries) => {
            let mut pairs = vec![];
            for (k, v) in entries.iter() {
                pairs.push((k.clone(), from_json(i, v.clone(), hooks)?));
            }
            if let Some(hook) = &hooks.pairs {
                let pairs = pairs
                    .into_iter()
                    .map(|(k, v)| Value::tuple(vec![Value::str(k), v]))
                    .collect();
                return i.call(hook, Arguments::new(vec![Value::list(pairs)]));
            }
            let mut m = Map::data();
            for (k, v) in pairs {
                m.insert_str(&k, v);
            }
            let m = Value::map(m);
            match &hooks.object {
                Some(hook) => i.call(hook, Arguments::new(vec![m]))?,
                None => m,
            }
        }
    })
}
