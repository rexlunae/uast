//! How `json.dumps` writes a value: what it does with keys JSON has no
//! form of, with out-of-range floats, and with a value met inside itself,
//! written straight to text as CPython's encoder writes it.

use crate::library::builtins::{merge_sort, raise};
use crate::library::exception_class::ExceptionClass;
use crate::library::format::{py_repr, py_str};
use crate::library::helpers::{integer, opt};
use std::fmt::Write;
use uast_eval::{Arguments, Exception, Interpreter, Value};

/// How `dumps` was asked to write.
struct Options<'a> {
    sort_keys: bool,
    skipkeys: bool,
    allow_nan: bool,
    check_circular: bool,
    ensure_ascii: bool,
    /// What each level of nesting is indented by; none for one line.
    indent: Option<String>,
    item_separator: String,
    key_separator: String,
    default: Option<&'a Value>,
}

/// Writes `v` as JSON to `out`; what JSON has no form of is given to
/// `default`, when there is one, and what it returns written instead.
/// `markers` holds the containers (and values given to `default`) being
/// written, so a value met again inside itself is refused, as CPython
/// refuses it, rather than written forever. Each key of a dict is written
/// as it comes, so two keys that read the same (`1` and `"1"`) are both
/// written, as CPython writes them.
fn write_json(
    i: &mut Interpreter,
    v: &Value,
    options: &Options,
    markers: &mut Vec<i128>,
    out: &mut String,
) -> Result<(), Exception> {
    match v {
        Value::None => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Int(n) => {
            let _ = write!(out, "{n}");
        }
        Value::Float(f) => out.push_str(&float_text(i, *f, options)?),
        Value::Str(s) => quote(s, options.ensure_ascii, out),
        Value::List(_) | Value::Tuple(_) => {
            mark(i, markers, v, options)?;
            let items = i.elements(v)?;
            if items.is_empty() {
                out.push_str("[]");
            } else {
                out.push('[');
                let depth = markers.len();
                for (n, item) in items.iter().enumerate() {
                    separate(n, depth, options, out);
                    write_json(i, item, options, markers, out)?;
                }
                close(depth, options, out);
                out.push(']');
            }
            markers.pop();
        }
        Value::Map(m) => {
            mark(i, markers, v, options)?;
            let mut entries: Vec<(Value, Value)> = m
                .borrow()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            // CPython sorts the items as they are, before their keys are
            // written: 2 before 10, and str with int refused.
            if options.sort_keys {
                entries = merge_sort(i, entries, false)?;
            }
            out.push('{');
            let depth = markers.len();
            let mut written = 0;
            for (k, v) in entries {
                let Some(key) = key_text(i, &k, options)? else {
                    continue;
                };
                separate(written, depth, options, out);
                quote(&key, options.ensure_ascii, out);
                out.push_str(&options.key_separator);
                write_json(i, &v, options, markers, out)?;
                written += 1;
            }
            if written > 0 {
                close(depth, options, out);
            }
            out.push('}');
            markers.pop();
        }
        other => {
            // A subclass of dict, list, str, int or float (a defaultdict, an
            // OrderedDict) is written as the value it extends, as CPython
            // writes it.
            if let Some(inner) = i.host().unwrap(other) {
                return write_json(i, &inner, options, markers, out);
            }
            if let Some(default) = options.default {
                mark(i, markers, other, options)?;
                let made = i.call(default, Arguments::new(vec![other.clone()]))?;
                write_json(i, &made, options, markers, out)?;
                markers.pop();
                return Ok(());
            }
            let class = class_name(i, other);
            return Err(raise(
                i,
                ExceptionClass::TypeError,
                vec![Value::str(format!(
                    "Object of type {class} is not JSON serializable"
                ))],
            ));
        }
    }
    Ok(())
}

/// Notes that `v` is being written, refusing it when it already is.
fn mark(
    i: &mut Interpreter,
    markers: &mut Vec<i128>,
    v: &Value,
    options: &Options,
) -> Result<(), Exception> {
    let id = v.identity();
    if !markers.contains(&id) {
        markers.push(id);
        return Ok(());
    }
    Err(if options.check_circular {
        raise(
            i,
            ExceptionClass::ValueError,
            vec![Value::str("Circular reference detected")],
        )
    } else {
        raise(
            i,
            ExceptionClass::RecursionError,
            vec![Value::str(
                "maximum recursion depth exceeded while encoding a JSON object",
            )],
        )
    })
}

/// What goes before the `n`th item of a container `depth` deep: the item
/// separator after the first, and with an indent a new line indented.
fn separate(n: usize, depth: usize, options: &Options, out: &mut String) {
    match &options.indent {
        Some(indent) => {
            if n > 0 {
                out.push_str(&options.item_separator);
            }
            out.push('\n');
            out.push_str(&indent.repeat(depth));
        }
        None if n > 0 => out.push_str(&options.item_separator),
        None => {}
    }
}

/// What goes before the closing bracket of a container `depth` deep.
fn close(depth: usize, options: &Options, out: &mut String) {
    if let Some(indent) = &options.indent {
        out.push('\n');
        out.push_str(&indent.repeat(depth - 1));
    }
}

/// The name of the class of `v`, as CPython's errors give it.
fn class_name(i: &mut Interpreter, v: &Value) -> String {
    match v {
        Value::Object(o) => o.class.name.to_string(),
        _ => crate::library::sys_module::class_name(i, v),
    }
}

/// A float as JSON writes it: as `repr` gives it, and NaN and the
/// infinities by JavaScript's names when `allow_nan` lets them through.
fn float_text(i: &mut Interpreter, f: f64, options: &Options) -> Result<String, Exception> {
    if f.is_finite() {
        return py_repr(i, &Value::Float(f));
    }
    if !options.allow_nan {
        return Err(out_of_range(i, f));
    }
    Ok(match f {
        f if f.is_nan() => "NaN",
        f if f > 0.0 => "Infinity",
        _ => "-Infinity",
    }
    .into())
}

/// The text a dict key is written as; none when `skipkeys` passes it over.
/// A key of a str, int or float subclass is written as the value it
/// extends.
fn key_text(
    i: &mut Interpreter,
    k: &Value,
    options: &Options,
) -> Result<Option<String>, Exception> {
    let unwrapped = i.host().unwrap(k);
    Ok(Some(match unwrapped.as_ref().unwrap_or(k) {
        Value::Str(s) => s.to_string(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::None => "null".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(f) => float_text(i, *f, options)?,
        _ if options.skipkeys => return Ok(None),
        // The class named is the key's own, a subclass of bytes or tuple
        // included.
        _ => {
            let class = class_name(i, k);
            return Err(raise(
                i,
                ExceptionClass::TypeError,
                vec![Value::str(format!(
                    "keys must be str, int, float, bool or None, not {class}"
                ))],
            ));
        }
    }))
}

/// `s` as a JSON string. With `ensure_ascii`, everything outside printable
/// ASCII is escaped (characters past U+FFFF as surrogate pairs); without,
/// only quotes, backslashes and control characters are.
fn quote(s: &str, ensure_ascii: bool, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c < ' ' || (ensure_ascii && c > '~') => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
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
        ExceptionClass::ValueError,
        vec![Value::str(format!(
            "Out of range float values are not JSON compliant: {shown}"
        ))],
    )
}

pub(crate) fn dump(
    i: &mut Interpreter,
    v: &Value,
    a: &Arguments,
    at: usize,
) -> Result<String, Exception> {
    // As CPython's: a number of spaces, or the string given.
    let indent = match opt(a, at + 4, "indent") {
        Some(Value::Str(s)) => Some(s.to_string()),
        Some(n) => Some(" ".repeat(integer(i, &n)?.max(0) as usize)),
        None => None,
    };
    let (item_separator, key_separator) = match a.keyword("separators") {
        Some(Value::Tuple(t)) if t.len() == 2 => (py_str(i, &t[0])?, py_str(i, &t[1])?),
        _ if indent.is_some() => (",".into(), ": ".into()),
        _ => (", ".into(), ": ".into()),
    };
    let default = a
        .keyword("default")
        .filter(|d| !matches!(d, Value::None))
        .cloned();
    let flag = |name: &str, unset: bool| a.keyword(name).map_or(unset, Value::truthy);
    let options = Options {
        sort_keys: flag("sort_keys", false),
        skipkeys: flag("skipkeys", false),
        allow_nan: flag("allow_nan", true),
        check_circular: flag("check_circular", true),
        ensure_ascii: flag("ensure_ascii", true),
        indent,
        item_separator,
        key_separator,
        default: default.as_ref(),
    };
    let mut out = String::new();
    write_json(i, v, &options, &mut vec![], &mut out)?;
    Ok(out)
}
