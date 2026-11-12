//! `format!` and its kin: format strings, `Display` and `Debug`.

use crate::library::collections::{RangeValue, RustMap};
use crate::library::helpers::*;
use crate::library::values::*;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, Exception, Interpreter, Value};

/// How one `{}` of a format string says to show its argument.
#[derive(Debug, Clone, Default)]
pub struct Spec {
    pub fill: Option<char>,
    pub align: Option<char>,
    pub plus: bool,
    pub alternate: bool,
    pub zero: bool,
    pub width: Option<usize>,
    pub precision: Option<usize>,
    /// `""`, `"?"`, `"x"`, `"X"`, `"o"`, `"b"`, `"e"`, `"E"`.
    pub kind: String,
}

/// A `Formatter` a program's `fmt` writes to.
pub struct Formatter {
    pub buffer: RefCell<String>,
    pub spec: Spec,
}

/// A `debug_struct`, `debug_tuple`, `debug_list`, `debug_set` or
/// `debug_map` being built.
pub struct DebugBuilder {
    pub kind: &'static str,
    pub name: String,
    pub formatter: Value,
    pub fields: RefCell<Vec<(Option<String>, Value)>>,
}

/// `$format(template, arguments...)`: the text, as a new `String`.
pub(crate) fn format(i: &mut Interpreter, a: Arguments) -> Outcome {
    let template = text(&arg(&a, 0)).unwrap_or_default();
    let positional = a.positional[1..].to_vec();
    let named = a.keywords.clone();
    let s = render(i, &template, &positional, &named)?;
    Ok(string(s))
}

pub(crate) fn render(
    i: &mut Interpreter,
    template: &str,
    positional: &[Value],
    named: &[(Rc<str>, Value)],
) -> Result<String, Exception> {
    let mut out = String::new();
    let mut chars = template.chars().peekable();
    let mut next_argument = 0usize;
    let lookup = |name: &str| {
        named
            .iter()
            .find(|(k, _)| &**k == name)
            .map(|(_, v)| v.clone())
    };
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut inside = String::new();
                for c in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                    inside.push(c);
                }
                let (which, spec_text) = match inside.find(':') {
                    Some(at) => (
                        inside[..at].trim().to_string(),
                        inside[at + 1..].to_string(),
                    ),
                    None => (inside.trim().to_string(), String::new()),
                };
                let mut spec = parse_spec(&spec_text);
                // Width and precision named or numbered with `$`, or taken
                // from the next argument with `.*`.
                let resolve = |text: &str, next: &mut usize| -> Option<usize> {
                    if text == "*" {
                        let v = positional.get(*next).and_then(int_of);
                        *next += 1;
                        return v.map(|n| n as usize);
                    }
                    let name = text.trim_end_matches('$');
                    match name.parse::<usize>() {
                        Ok(n) => positional.get(n).and_then(int_of).map(|n| n as usize),
                        Err(_) => lookup(name).and_then(|v| int_of(&v)).map(|n| n as usize),
                    }
                };
                if let Some(w) = width_reference(&spec_text) {
                    spec.width = resolve(&w, &mut next_argument);
                }
                if let Some(p) = precision_reference(&spec_text) {
                    spec.precision = resolve(&p, &mut next_argument);
                }
                let value = if which.is_empty() {
                    let v = positional.get(next_argument).cloned();
                    next_argument += 1;
                    v
                } else if let Ok(n) = which.parse::<usize>() {
                    positional.get(n).cloned()
                } else {
                    lookup(&which)
                };
                let Some(value) = value else {
                    return Err(wrong(i, format!("format argument {{{inside}}} not given")));
                };
                out.push_str(&with_spec(i, &value, &spec)?);
            }
            _ => out.push(c),
        }
    }
    Ok(out)
}

fn width_reference(spec: &str) -> Option<String> {
    let before = spec.split('.').next().unwrap_or("");
    let at = before.find('$')?;
    let start = before[..at]
        .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map_or(0, |s| s + 1);
    Some(before[start..at].to_string())
}

fn precision_reference(spec: &str) -> Option<String> {
    let after = &spec[spec.find('.')? + 1..];
    if after.starts_with('*') {
        return Some("*".into());
    }
    let end = after.find('$')?;
    Some(after[..end].to_string())
}

pub(crate) fn parse_spec(text: &str) -> Spec {
    let mut spec = Spec::default();
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let is_align = |c: char| matches!(c, '<' | '>' | '^');
    if chars.len() >= 2 && is_align(chars[1]) {
        spec.fill = Some(chars[0]);
        spec.align = Some(chars[1]);
        at = 2;
    } else if !chars.is_empty() && is_align(chars[0]) {
        spec.align = Some(chars[0]);
        at = 1;
    }
    if chars.get(at) == Some(&'+') {
        spec.plus = true;
        at += 1;
    } else if chars.get(at) == Some(&'-') {
        at += 1;
    }
    if chars.get(at) == Some(&'#') {
        spec.alternate = true;
        at += 1;
    }
    if chars.get(at) == Some(&'0')
        && chars
            .get(at + 1)
            .is_some_and(|c| c.is_ascii_digit() || *c != '$')
    {
        spec.zero = true;
        at += 1;
    }
    let mut width = String::new();
    while at < chars.len()
        && (chars[at].is_alphanumeric() || chars[at] == '_')
        && !matches!(chars[at], '?')
    {
        width.push(chars[at]);
        at += 1;
    }
    if chars.get(at) == Some(&'$') {
        at += 1;
        width.clear();
    } else if !width.is_empty() && !width.chars().all(|c| c.is_ascii_digit()) {
        // A type letter, not a width.
        at -= width.len();
        width.clear();
    }
    spec.width = width.parse().ok();
    if chars.get(at) == Some(&'.') {
        at += 1;
        let mut precision = String::new();
        while at < chars.len()
            && (chars[at].is_alphanumeric() || chars[at] == '_' || chars[at] == '*')
        {
            precision.push(chars[at]);
            at += 1;
            if precision == "*" {
                break;
            }
        }
        if chars.get(at) == Some(&'$') {
            at += 1;
        } else if let Ok(p) = precision.parse() {
            spec.precision = Some(p);
        } else if precision != "*" {
            at -= precision.len();
        }
    }
    spec.kind = chars[at.min(chars.len())..]
        .iter()
        .collect::<String>()
        .trim()
        .to_string();
    spec
}

/// `value` shown as `spec` says.
pub(crate) fn with_spec(
    i: &mut Interpreter,
    value: &Value,
    spec: &Spec,
) -> Result<String, Exception> {
    let v = deref(value);
    let body = match spec.kind.as_str() {
        "?" | "#?" => debug(i, &v, spec.alternate, 0)?,
        "x" | "X" | "o" | "b" | "x?" | "X?" => {
            let n = int_of(&v).unwrap_or(0);
            let kind = spec.kind.trim_end_matches('?');
            let (digits, prefix) = match kind {
                "x" => (format!("{n:x}"), "0x"),
                "X" => (format!("{n:X}"), "0x"),
                "o" => (format!("{n:o}"), "0o"),
                _ => (format!("{n:b}"), "0b"),
            };
            let digits = if n < 0 {
                // Two's complement in the narrowest width that holds it.
                let bits = if n >= i32::MIN as i128 { 32 } else { 64 };
                let u = n & ((1i128 << bits) - 1);
                match kind {
                    "x" => format!("{u:x}"),
                    "X" => format!("{u:X}"),
                    "o" => format!("{u:o}"),
                    _ => format!("{u:b}"),
                }
            } else {
                digits
            };
            if spec.alternate {
                return Ok(pad_number(prefix, &digits, spec));
            }
            digits
        }
        "e" | "E" => {
            let f = float_of(&v).unwrap_or(0.0);
            let s = match spec.precision {
                Some(p) => format!("{f:.p$e}"),
                None => format!("{f:e}"),
            };
            if spec.kind == "E" {
                s.to_uppercase()
            } else {
                s
            }
        }
        _ => match &v {
            Value::Float(f) => {
                let s = match spec.precision {
                    Some(p) => format!("{f:.p$}"),
                    None => format!("{f}"),
                };
                if spec.plus && *f >= 0.0 {
                    format!("+{s}")
                } else {
                    s
                }
            }
            Value::Int(n) => {
                if spec.plus && *n >= 0 {
                    format!("+{n}")
                } else {
                    n.to_string()
                }
            }
            _ => {
                let s = display_with(i, &v, spec)?;
                match spec.precision {
                    Some(p) if is_text(&v) => s.chars().take(p).collect(),
                    _ => s,
                }
            }
        },
    };
    let numeric = matches!(v, Value::Int(_) | Value::Float(_));
    if spec.zero && numeric {
        let (sign, digits) = match body.strip_prefix('-') {
            Some(d) => ("-", d.to_string()),
            None => match body.strip_prefix('+') {
                Some(d) => ("+", d.to_string()),
                None => ("", body.clone()),
            },
        };
        return Ok(pad_number(sign, &digits, spec));
    }
    Ok(pad(&body, spec, if numeric { '>' } else { '<' }))
}

fn pad_number(prefix: &str, digits: &str, spec: &Spec) -> String {
    let width = spec.width.unwrap_or(0);
    let len = prefix.len() + digits.chars().count();
    if spec.zero && width > len {
        format!("{prefix}{}{digits}", "0".repeat(width - len))
    } else {
        pad(&format!("{prefix}{digits}"), spec, '>')
    }
}

/// `text` padded to the spec's width.
pub(crate) fn pad(text: &str, spec: &Spec, default_align: char) -> String {
    let width = spec.width.unwrap_or(0);
    let len = text.chars().count();
    if width <= len {
        return text.to_string();
    }
    let fill = spec.fill.unwrap_or(' ');
    let gap = width - len;
    let (left, right) = match spec.align.unwrap_or(default_align) {
        '<' => (0, gap),
        '^' => (gap / 2, gap - gap / 2),
        _ => (gap, 0),
    };
    let f = |n: usize| std::iter::repeat_n(fill, n).collect::<String>();
    format!("{}{text}{}", f(left), f(right))
}

/// `value` as `{}` shows it.
pub(crate) fn display(i: &mut Interpreter, value: &Value) -> Result<String, Exception> {
    display_with(i, value, &Spec::default())
}

fn display_with(i: &mut Interpreter, value: &Value, spec: &Spec) -> Result<String, Exception> {
    let v = deref(value);
    if let Some(t) = text(&v)
        && v.opaque::<PathValue>().is_none()
    {
        return Ok(t);
    }
    Ok(match &v {
        Value::Int(n) => n.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::None => "()".into(),
        Value::Object(_) => {
            for name in ["Display::fmt", "fmt"] {
                if let Ok(f) = i.member(&v, name)
                    && !matches!(f, Value::Native(_))
                {
                    return user_fmt(i, &f, spec);
                }
            }
            let short = class_name(&v).unwrap_or_default();
            if let Some(f) = user_impl(i, &v, "Display::fmt") {
                return user_fmt_with(i, &f, &v, spec);
            }
            return Err(wrong(i, format!("{short} has no Display impl")));
        }
        Value::Opaque(o) => {
            if let Some(e) = o.downcast_ref::<IoError>() {
                match e.code {
                    Some(code) => format!("{} (os error {code})", strip_os(&e.message)),
                    None => e.message.clone(),
                }
            } else if let Some(e) = o.downcast_ref::<ContextError>() {
                let context = e.context.clone();
                let mut s = display(i, &context)?;
                if spec.alternate {
                    let cause = e.cause.clone();
                    s.push_str(": ");
                    s.push_str(&display(i, &cause)?);
                }
                s
            } else if let Some(s) = o.downcast_ref::<ExitStatus>() {
                format!("exit status: {}", s.0)
            } else if let Some(p) = o.downcast_ref::<PathValue>() {
                p.0.borrow().display().to_string()
            } else if let Some(c) = o.downcast_ref::<Cell>() {
                let inner = c.0.borrow().clone();
                display(i, &inner)?
            } else if let Some(p) = o.downcast_ref::<Panic>() {
                p.0.clone()
            } else {
                return Err(wrong(i, "a value without Display"));
            }
        }
        other => return Err(wrong(i, format!("a {} without Display", other.kind_name()))),
    })
}

fn strip_os(message: &str) -> &str {
    message.split(" (os error").next().unwrap_or(message)
}

/// A `fmt` method the program gave a standard type, or every type.
fn user_impl(i: &mut Interpreter, v: &Value, name: &str) -> Option<Value> {
    let _ = v;
    let h = host(i);
    h.impls.get("*").and_then(|m| m.get_str(name))
}

fn user_fmt(i: &mut Interpreter, bound: &Value, spec: &Spec) -> Result<String, Exception> {
    let formatter = Value::Opaque(Rc::new(Formatter {
        buffer: RefCell::new(String::new()),
        spec: spec.clone(),
    }));
    let r = i.call(bound, Arguments::new(vec![formatter.clone()]))?;
    if let Some(Err(e)) = result_of(&r) {
        let shown = debug(i, &e, false, 0)?;
        return Err(panic(format!(
            "a Display implementation returned an error: {shown}"
        )));
    }
    Ok(formatter
        .opaque::<Formatter>()
        .map(|f| f.buffer.borrow().clone())
        .unwrap_or_default())
}

fn user_fmt_with(
    i: &mut Interpreter,
    f: &Value,
    v: &Value,
    spec: &Spec,
) -> Result<String, Exception> {
    let formatter = Value::Opaque(Rc::new(Formatter {
        buffer: RefCell::new(String::new()),
        spec: spec.clone(),
    }));
    i.call(f, Arguments::new(vec![v.clone(), formatter.clone()]))?;
    Ok(formatter
        .opaque::<Formatter>()
        .map(|f| f.buffer.borrow().clone())
        .unwrap_or_default())
}

/// `value` as `{:?}` (or with `pretty`, `{:#?}`) shows it.
pub(crate) fn debug(
    i: &mut Interpreter,
    value: &Value,
    pretty: bool,
    depth: usize,
) -> Result<String, Exception> {
    let v = deref(value);
    let indent = |d: usize| "    ".repeat(d);
    let list = |i: &mut Interpreter,
                open: &str,
                close: &str,
                items: Vec<Value>|
     -> Result<String, Exception> {
        if items.is_empty() {
            return Ok(format!("{open}{close}"));
        }
        let mut parts = vec![];
        for x in items {
            parts.push(debug(i, &x, pretty, depth + 1)?);
        }
        Ok(if pretty {
            let inner: String = parts
                .iter()
                .map(|p| format!("{}{p},\n", indent(depth + 1)))
                .collect();
            format!("{open}\n{inner}{}{close}", indent(depth))
        } else {
            format!("{open}{}{close}", parts.join(", "))
        })
    };
    if is_text(&v) {
        return Ok(format!("{:?}", text(&v).unwrap_or_default()));
    }
    Ok(match &v {
        Value::Int(n) => n.to_string(),
        Value::Float(f) => format!("{f:?}"),
        Value::Bool(b) => b.to_string(),
        Value::None => "()".into(),
        Value::List(l) => {
            let items = l.borrow().clone();
            list(i, "[", "]", items)?
        }
        Value::Bytes(b) => list(
            i,
            "[",
            "]",
            b.iter().map(|x| Value::Int(*x as i128)).collect(),
        )?,
        Value::Tuple(t) => {
            if t.len() == 1 && !pretty {
                format!("({},)", debug(i, &t[0], pretty, depth + 1)?)
            } else {
                list(i, "(", ")", t.to_vec())?
            }
        }
        Value::Object(o) => {
            if let Some(f) = o.class.member("Debug::fmt")
                && !matches!(f, Value::Native(_))
            {
                let spec = Spec {
                    alternate: pretty,
                    kind: "?".into(),
                    ..Spec::default()
                };
                return user_fmt_with(i, &f, &v, &spec);
            }
            let name = o.class.name.to_string();
            let kind = match o.class.member("$kind") {
                Some(Value::Str(k)) => k.to_string(),
                _ => "named".into(),
            };
            let fields = match o.class.member("$fields") {
                Some(Value::Tuple(t)) => t.iter().filter_map(text).collect::<Vec<_>>(),
                _ => vec![],
            };
            let values: Vec<Value> = fields
                .iter()
                .map(|f| o.fields.borrow().get_str(f).unwrap_or(Value::None))
                .collect();
            match kind.as_str() {
                "unit" | "enum" => name,
                "tuple" => {
                    let inner = list(i, "(", ")", values)?;
                    format!("{name}{inner}")
                }
                _ => {
                    if fields.is_empty() {
                        return Ok(name);
                    }
                    let mut parts = vec![];
                    for (f, x) in fields.iter().zip(values) {
                        parts.push(format!("{f}: {}", debug(i, &x, pretty, depth + 1)?));
                    }
                    if pretty {
                        let inner: String = parts
                            .iter()
                            .map(|p| format!("{}{p},\n", indent(depth + 1)))
                            .collect();
                        format!("{name} {{\n{inner}{}}}", indent(depth))
                    } else {
                        format!("{name} {{ {} }}", parts.join(", "))
                    }
                }
            }
        }
        Value::Opaque(o) => {
            if let Some(m) = o.downcast_ref::<RustMap>() {
                let items = m.items(i)?;
                if m.set {
                    list(i, "{", "}", items.into_iter().map(|(k, _)| k).collect())?
                } else {
                    if items.is_empty() {
                        return Ok("{}".into());
                    }
                    let mut parts = vec![];
                    for (k, x) in items {
                        parts.push(format!(
                            "{}: {}",
                            debug(i, &k, pretty, depth + 1)?,
                            debug(i, &x, pretty, depth + 1)?
                        ));
                    }
                    if pretty {
                        let inner: String = parts
                            .iter()
                            .map(|p| format!("{}{p},\n", indent(depth + 1)))
                            .collect();
                        format!("{{\n{inner}{}}}", indent(depth))
                    } else {
                        format!("{{{}}}", parts.join(", "))
                    }
                }
            } else if let Some(p) = o.downcast_ref::<PathValue>() {
                format!("{:?}", p.0.borrow())
            } else if let Some(e) = o.downcast_ref::<IoError>() {
                match e.code {
                    Some(code) => format!(
                        "Os {{ code: {code}, kind: {}, message: {:?} }}",
                        e.kind,
                        strip_os(&e.message)
                    ),
                    None => format!("Custom {{ kind: {}, error: {:?} }}", e.kind, e.message),
                }
            } else if let Some(e) = o.downcast_ref::<ContextError>() {
                let (context, cause) = (e.context.clone(), e.cause.clone());
                format!(
                    "{}\n\nCaused by:\n    {}",
                    display(i, &context)?,
                    display(i, &cause)?
                )
            } else if let Some(s) = o.downcast_ref::<ExitStatus>() {
                format!("ExitStatus(unix_wait_status({}))", s.0 << 8)
            } else if let Some(r) = o.downcast_ref::<RangeValue>() {
                let (start, end) = (r.start.clone(), r.end.clone());
                let s = if matches!(start, Value::None) {
                    String::new()
                } else {
                    debug(i, &start, pretty, depth)?
                };
                let e = if matches!(end, Value::None) {
                    String::new()
                } else {
                    debug(i, &end, pretty, depth)?
                };
                format!("{s}{}{e}", if r.inclusive { "..=" } else { ".." })
            } else if let Some(c) = o.downcast_ref::<Cell>() {
                let inner = c.0.borrow().clone();
                format!("RefCell {{ value: {} }}", debug(i, &inner, pretty, depth)?)
            } else {
                "<opaque>".into()
            }
        }
        other => format!("<{}>", other.kind_name()),
    })
}

/// A value's text without running the program: for messages.
pub(crate) fn plain(value: &Value) -> String {
    let v = deref(value);
    if let Some(t) = text(&v) {
        return t;
    }
    match &v {
        Value::Int(n) => n.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::None => "()".into(),
        _ => debug_plain(&v),
    }
}

/// A value's `Debug` without running the program.
pub(crate) fn debug_plain(value: &Value) -> String {
    let v = deref(value);
    if is_text(&v) {
        return format!("{:?}", text(&v).unwrap_or_default());
    }
    match &v {
        Value::Int(n) => n.to_string(),
        Value::Float(f) => format!("{f:?}"),
        Value::Bool(b) => b.to_string(),
        Value::None => "()".into(),
        Value::List(l) => format!(
            "[{}]",
            l.borrow()
                .iter()
                .map(debug_plain)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Tuple(t) => format!(
            "({})",
            t.iter().map(debug_plain).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(o) => {
            let fields: Vec<String> = o
                .fields
                .borrow()
                .iter()
                .map(|(k, x)| format!("{}: {}", plain(k), debug_plain(x)))
                .collect();
            if fields.is_empty() {
                o.class.name.to_string()
            } else {
                format!("{} {{ {} }}", o.class.name, fields.join(", "))
            }
        }
        Value::Opaque(o) => {
            if let Some(e) = o.downcast_ref::<IoError>() {
                e.message.clone()
            } else if let Some(p) = o.downcast_ref::<Panic>() {
                p.0.clone()
            } else {
                "<opaque>".into()
            }
        }
        other => format!("<{}>", other.kind_name()),
    }
}

/// Calls the `Formatter` (or debug builder) method `name`.
pub(crate) fn formatter_method(
    i: &mut Interpreter,
    receiver: &Value,
    name: &str,
    a: Arguments,
) -> Outcome {
    let v = deref(receiver);
    if let Some(b) = v.opaque::<DebugBuilder>() {
        return builder_method(i, &v, b, name, a);
    }
    let Some(f) = v.opaque::<Formatter>() else {
        return Err(wrong(i, "a formatter method of something else"));
    };
    let a0 = arg(&a, 0);
    Ok(match name {
        "write_str" | "write_fmt" | "write_char" => {
            f.buffer
                .borrow_mut()
                .push_str(&text(&a0).unwrap_or_default());
            ok(i, Value::None)
        }
        "pad" | "pad_integral" => {
            let s = text(&a0).unwrap_or_default();
            let padded = pad(&s, &f.spec, '<');
            f.buffer.borrow_mut().push_str(&padded);
            ok(i, Value::None)
        }
        "alternate" => Value::Bool(f.spec.alternate),
        "sign_plus" => Value::Bool(f.spec.plus),
        "width" => option(i, f.spec.width.map(|w| Value::Int(w as i128))),
        "precision" => option(i, f.spec.precision.map(|w| Value::Int(w as i128))),
        "fill" => Value::str(f.spec.fill.unwrap_or(' ').to_string()),
        "debug_struct" | "debug_tuple" | "debug_list" | "debug_set" | "debug_map" => {
            let kind = match name {
                "debug_struct" => "struct",
                "debug_tuple" => "tuple",
                "debug_list" => "list",
                "debug_set" => "set",
                _ => "map",
            };
            Value::Opaque(Rc::new(DebugBuilder {
                kind,
                name: text(&a0).unwrap_or_default(),
                formatter: v.clone(),
                fields: RefCell::new(vec![]),
            }))
        }
        _ => return Err(wrong(i, format!("a Formatter has no method {name}"))),
    })
}

fn builder_method(
    i: &mut Interpreter,
    v: &Value,
    b: &DebugBuilder,
    name: &str,
    a: Arguments,
) -> Outcome {
    match name {
        "field" => {
            let (label, value) = if b.kind == "struct" {
                (text(&arg(&a, 0)), arg(&a, 1))
            } else {
                (None, arg(&a, 0))
            };
            b.fields.borrow_mut().push((label, value));
            Ok(v.clone())
        }
        "entry" => {
            if b.kind == "map" {
                let pair = Value::tuple(vec![arg(&a, 0), arg(&a, 1)]);
                b.fields.borrow_mut().push((Some("$pair".into()), pair));
            } else {
                b.fields.borrow_mut().push((None, arg(&a, 0)));
            }
            Ok(v.clone())
        }
        "entries" => {
            for x in crate::library::iterators::collect_all(i, &arg(&a, 0))? {
                if b.kind == "map" {
                    b.fields.borrow_mut().push((Some("$pair".into()), x));
                } else {
                    b.fields.borrow_mut().push((None, x));
                }
            }
            Ok(v.clone())
        }
        "finish" | "finish_non_exhaustive" => {
            let pretty = b
                .formatter
                .opaque::<Formatter>()
                .is_some_and(|f| f.spec.alternate);
            let mut parts = vec![];
            for (label, x) in b.fields.borrow().clone() {
                parts.push(match label.as_deref() {
                    Some("$pair") => match deref(&x) {
                        Value::Tuple(t) => format!(
                            "{}: {}",
                            debug(i, &t[0], pretty, 0)?,
                            debug(i, &t[1], pretty, 0)?
                        ),
                        _ => debug(i, &x, pretty, 0)?,
                    },
                    Some(l) => format!("{l}: {}", debug(i, &x, pretty, 0)?),
                    None => debug(i, &x, pretty, 0)?,
                });
            }
            let (open, close) = match b.kind {
                "struct" => (format!("{} {{ ", b.name), " }".to_string()),
                "tuple" => (format!("{}(", b.name), ")".to_string()),
                "list" => ("[".to_string(), "]".to_string()),
                _ => ("{".to_string(), "}".to_string()),
            };
            let s = if parts.is_empty() {
                if b.kind == "struct" || b.kind == "tuple" {
                    b.name.clone()
                } else {
                    format!("{}{}", open.trim(), close.trim())
                }
            } else if pretty {
                // Each field on a line of its own, indented, with what it
                // shows over several lines indented with it.
                let inner: String = parts
                    .iter()
                    .map(|p| format!("    {},\n", p.replace('\n', "\n    ")))
                    .collect();
                format!("{}\n{inner}{}", open.trim_end(), close.trim_start())
            } else {
                format!("{open}{}{close}", parts.join(", "))
            };
            if let Some(f) = b.formatter.opaque::<Formatter>() {
                f.buffer.borrow_mut().push_str(&s);
            }
            Ok(ok(i, Value::None))
        }
        _ => Err(wrong(i, format!("a debug builder has no method {name}"))),
    }
}
