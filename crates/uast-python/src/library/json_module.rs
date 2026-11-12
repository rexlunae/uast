//! The `json` module, through rython's `stdpython` encoder and decoder.

use crate::library::builtins::raise;
use crate::library::format::{py_repr, py_str};
use crate::library::helpers::{Outcome, arg, integer, native, opt, text};
use crate::library::modules::module_of;
use stdpython::stdlib::json::{JSONDecoder, JSONEncoder, JSONValue};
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
                None => Err(raise(i, "ValueError", vec![Value::str(e.message)])),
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
            let mut m = Map::new();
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

/// How `dumps` was asked to write: what it does with keys JSON has no
/// form of, with out-of-range floats, and with a value met inside itself.
struct Options<'a> {
    sort_keys: bool,
    skipkeys: bool,
    allow_nan: bool,
    check_circular: bool,
    default: Option<&'a Value>,
}

/// `v` as JSON; what JSON has no form of is given to `default`, when there
/// is one, and what it returns written instead. `markers` holds the
/// containers (and values given to `default`) being written, so a value
/// met again inside itself is refused, as CPython refuses it, rather than
/// written forever.
fn to_json(
    i: &mut Interpreter,
    v: &Value,
    options: &Options,
    markers: &mut Vec<i128>,
) -> Result<JSONValue, Exception> {
    let marked = |i: &mut Interpreter, markers: &mut Vec<i128>, v: &Value| {
        let id = v.identity();
        if !markers.contains(&id) {
            markers.push(id);
            return Ok(());
        }
        Err(if options.check_circular {
            raise(
                i,
                "ValueError",
                vec![Value::str("Circular reference detected")],
            )
        } else {
            raise(
                i,
                "RecursionError",
                vec![Value::str(
                    "maximum recursion depth exceeded while encoding a JSON object",
                )],
            )
        })
    };
    Ok(match v {
        Value::None => JSONValue::Null,
        Value::Bool(b) => JSONValue::Bool(*b),
        Value::Int(n) => match i64::try_from(*n) {
            Ok(n) => JSONValue::Int(n),
            Err(_) => JSONValue::BigInt(n.to_string()),
        },
        Value::Float(f) => {
            if !f.is_finite() && !options.allow_nan {
                return Err(out_of_range(i, *f));
            }
            JSONValue::Float(*f)
        }
        Value::Str(s) => JSONValue::String(s.to_string()),
        Value::List(_) | Value::Tuple(_) => {
            marked(i, markers, v)?;
            let mut out = vec![];
            for e in i.elements(v)? {
                out.push(to_json(i, &e, options, markers)?);
            }
            markers.pop();
            JSONValue::Array(out)
        }
        Value::Map(m) => {
            marked(i, markers, v)?;
            let entries: Vec<(Value, Value)> = m
                .borrow()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let mut keyed = vec![];
            for (k, v) in entries {
                let key = match &k {
                    Value::Str(s) => s.to_string(),
                    Value::Bool(true) => "true".into(),
                    Value::Bool(false) => "false".into(),
                    Value::None => "null".into(),
                    Value::Int(n) => n.to_string(),
                    Value::Float(f) if f.is_nan() || f.is_infinite() => {
                        if !options.allow_nan {
                            return Err(out_of_range(i, *f));
                        }
                        match *f {
                            f if f.is_nan() => "NaN".into(),
                            f if f > 0.0 => "Infinity".into(),
                            _ => "-Infinity".into(),
                        }
                    }
                    Value::Float(_) => py_repr(i, &k)?,
                    _ if options.skipkeys => continue,
                    other => {
                        let kind = match other {
                            Value::Object(o) => o.class.name.to_string(),
                            _ => other.kind_name().to_string(),
                        };
                        return Err(raise(
                            i,
                            "TypeError",
                            vec![Value::str(format!(
                                "keys must be str, int, float, bool or None, not {kind}"
                            ))],
                        ));
                    }
                };
                keyed.push((key, v));
            }
            if options.sort_keys {
                keyed.sort_by(|a, b| a.0.cmp(&b.0));
            }
            let mut out = stdpython::PyDict::new();
            for (k, v) in keyed {
                let v = to_json(i, &v, options, markers)?;
                out.insert(k, v);
            }
            markers.pop();
            JSONValue::Object(out)
        }
        other => {
            // A subclass of dict, list, str, int or float (a defaultdict, an
            // OrderedDict) is written as the value it extends, as CPython
            // writes it.
            if let Some(inner) = i.host().unwrap(other) {
                return to_json(i, &inner, options, markers);
            }
            if let Some(default) = options.default {
                marked(i, markers, other)?;
                let made = i.call(default, Arguments::new(vec![other.clone()]))?;
                let json = to_json(i, &made, options, markers)?;
                markers.pop();
                return Ok(json);
            }
            let kind = match other {
                Value::Object(o) => o.class.name.to_string(),
                _ => other.kind_name().to_string(),
            };
            return Err(raise(
                i,
                "TypeError",
                vec![Value::str(format!(
                    "Object of type {kind} is not JSON serializable"
                ))],
            ));
        }
    })
}

/// CPython's ValueError for a float JSON has no form of, when `allow_nan`
/// is false.
fn out_of_range(i: &mut Interpreter, f: f64) -> Exception {
    let shown = if f.is_nan() {
        "nan"
    } else if f > 0.0 {
        "inf"
    } else {
        "-inf"
    };
    raise(
        i,
        "ValueError",
        vec![Value::str(format!(
            "Out of range float values are not JSON compliant: {shown}"
        ))],
    )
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
    let default = a
        .keyword("default")
        .filter(|d| !matches!(d, Value::None))
        .cloned();
    let flag = |name: &str, unset: bool| a.keyword(name).map_or(unset, Value::truthy);
    let options = Options {
        sort_keys,
        skipkeys: flag("skipkeys", false),
        allow_nan: flag("allow_nan", true),
        check_circular: flag("check_circular", true),
        default: default.as_ref(),
    };
    let json = to_json(i, v, &options, &mut vec![])?;
    let encoder = JSONEncoder::with_options(
        options.skipkeys,
        ensure_ascii,
        options.check_circular,
        options.allow_nan,
        sort_keys,
        indent,
        separators,
    );
    Ok(encoder.encode(&json))
}
