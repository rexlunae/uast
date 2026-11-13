//! How Python shows values: `str`, `repr`, `%` formatting and format specs.

use crate::library::helpers::{Outcome, fail, float, integer, text};
use crate::library::py_set::PySet;
use crate::library::side::Side;
use crate::library::spec::Spec;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};

/// `str(value)`.
pub(crate) fn py_str(i: &mut Interpreter, v: &Value) -> Result<String, Exception> {
    match v {
        Value::Str(s) => Ok(s.to_string()),
        Value::Object(o) => {
            if let Some(f @ Value::Function(_)) = o.class.member("__str__") {
                let s = i.call(&f, Arguments::new(vec![v.clone()]))?;
                return py_str(i, &s);
            }
            if let Some(inner) = i.host().unwrap(v) {
                // Only str has a __str__ of its own: a class deriving from
                // another type shows as its __repr__ does.
                if !matches!(inner, Value::Str(_))
                    && let Some(f @ Value::Function(_)) = o.class.member("__repr__")
                {
                    let s = i.call(&f, Arguments::new(vec![v.clone()]))?;
                    return py_str(i, &s);
                }
                return py_str(i, &inner);
            }
            if is_exception(v) {
                let args = o.fields.borrow().get_str("args");
                return match args {
                    // An OS error with its number and message, and the file
                    // it was about, as Python shows it.
                    Some(Value::Tuple(t))
                        if (2..=3).contains(&t.len())
                            && descends(&o.class, "OSError")
                            && matches!(t[0], Value::Int(_)) =>
                    {
                        let mut shown =
                            format!("[Errno {}] {}", py_str(i, &t[0])?, py_str(i, &t[1])?);
                        if let Some(file) = t.get(2).filter(|f| !matches!(f, Value::None)) {
                            shown.push_str(&format!(": {}", py_repr(i, file)?));
                        }
                        Ok(shown)
                    }
                    // A missing key is shown as its repr, as Python does.
                    Some(Value::Tuple(t)) if t.len() == 1 && descends(&o.class, "KeyError") => {
                        py_repr(i, &t[0])
                    }
                    Some(Value::Tuple(t)) if t.len() == 1 => py_str(i, &t[0]),
                    Some(Value::Tuple(t)) if t.is_empty() => Ok(String::new()),
                    Some(other) => py_repr(i, &other),
                    None => Ok(String::new()),
                };
            }
            py_repr(i, v)
        }
        _ => py_repr(i, v),
    }
}

/// Whether `class` is the class named `name` or derives from it.
fn descends(class: &uast_eval::Class, name: &str) -> bool {
    &*class.name == name || class.bases.iter().any(|b| descends(b, name))
}

pub(crate) fn is_exception(v: &Value) -> bool {
    match v {
        Value::Object(o) => o.class.member("$exception").is_some(),
        _ => false,
    }
}

/// `repr(value)`.
pub(crate) fn py_repr(i: &mut Interpreter, v: &Value) -> Result<String, Exception> {
    // A container that holds itself is written `[...]` or `{...}` where
    // it comes again.
    let container = match v {
        Value::List(_) => Some("[...]"),
        Value::Map(m) if !m.borrow().is_namespace() => Some("{...}"),
        _ => None,
    };
    let Some(cycle) = container else {
        return repr_once(i, v);
    };
    let id = v.identity();
    if REPRS.with(|r| r.borrow().contains(&id)) {
        return Ok(cycle.into());
    }
    REPRS.with(|r| r.borrow_mut().push(id));
    let result = repr_once(i, v);
    REPRS.with(|r| r.borrow_mut().retain(|&x| x != id));
    result
}

thread_local! {
    /// The containers whose repr is being written, outermost first.
    static REPRS: std::cell::RefCell<Vec<i128>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn repr_once(i: &mut Interpreter, v: &Value) -> Result<String, Exception> {
    Ok(match v {
        Value::None => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(f) => float_repr(*f),
        Value::Str(s) => quote(s),
        Value::Bytes(b) => uast_eval::bytes_repr(b),
        Value::List(l) => {
            let items = l.borrow().clone();
            format!("[{}]", reprs(i, &items)?)
        }
        Value::Tuple(t) => {
            let shape = i
                .host_as::<crate::library::python_host::PythonHost>()
                .and_then(|host| host.named.shape(t));
            if let Some(shape) = shape {
                let mut parts = vec![];
                for (field, value) in shape.fields.iter().zip(t.iter()) {
                    parts.push(format!("{field}={}", py_repr(i, value)?));
                }
                return Ok(format!("{}({})", shape.name, parts.join(", ")));
            }
            if t.len() == 1 {
                format!("({},)", py_repr(i, &t[0])?)
            } else {
                format!("({})", reprs(i, t)?)
            }
        }
        Value::Map(m) if m.borrow().is_namespace() => {
            let m = m.borrow();
            let name = match m.get_str("__name__") {
                Some(Value::Str(n)) => n.to_string(),
                _ => "?".into(),
            };
            match m.get_str("__file__") {
                Some(Value::Str(f)) => format!("<module {} from {}>", quote(&name), quote(&f)),
                _ => format!("<module {} (built-in)>", quote(&name)),
            }
        }
        Value::Map(m) => {
            let entries: Vec<_> = m
                .borrow()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let mut parts = vec![];
            for (k, v) in entries {
                parts.push(format!("{}: {}", py_repr(i, &k)?, py_repr(i, &v)?));
            }
            format!("{{{}}}", parts.join(", "))
        }
        Value::Function(c) => format!("<function {}>", c.name()),
        Value::Native(n) => format!("<built-in function {}>", n.name),
        Value::Method(_) => "<bound method>".into(),
        Value::Class(c) => format!("<class '{}'>", c.name),
        Value::Object(o) => {
            if let Some(f @ Value::Function(_)) = o.class.member("__repr__") {
                let s = i.call(&f, Arguments::new(vec![v.clone()]))?;
                return py_str(i, &s);
            }
            if let Some(inner) = i.host().unwrap(v) {
                return py_repr(i, &inner);
            }
            if is_exception(v) {
                let args = o.fields.borrow().get_str("args");
                let inner = match args {
                    Some(Value::Tuple(t)) => reprs(i, &t)?,
                    _ => String::new(),
                };
                return Ok(format!("{}({inner})", o.class.name));
            }
            format!("<{} object>", o.class.name)
        }
        Value::Opaque(_) if v.opaque::<uast_eval::SliceValue>().is_some() => {
            let Some(b) = v.opaque::<uast_eval::SliceValue>() else {
                unreachable!()
            };
            let (start, stop, step) = (b.start.clone(), b.stop.clone(), b.step.clone());
            format!(
                "slice({}, {}, {})",
                py_repr(i, &start)?,
                py_repr(i, &stop)?,
                py_repr(i, &step)?
            )
        }
        Value::Opaque(_) => {
            if let Some(set) = v.opaque::<PySet>() {
                let keys = crate::library::set_order::ordered(set);
                if set.view {
                    return Ok(format!("dict_keys([{}])", reprs(i, &keys)?));
                }
                if keys.is_empty() {
                    return Ok("set()".into());
                }
                return Ok(format!("{{{}}}", reprs(i, &keys)?));
            }
            "<object>".into()
        }
    })
}

fn reprs(i: &mut Interpreter, items: &[Value]) -> Result<String, Exception> {
    let mut parts = Vec::with_capacity(items.len());
    for item in items {
        parts.push(py_repr(i, item)?);
    }
    Ok(parts.join(", "))
}

/// A string as Python's `repr` writes it.
pub(crate) fn quote(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

/// A float as Python's `repr` writes it: the shortest text that reads back.
pub(crate) fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let magnitude = f.abs();
    if magnitude != 0.0 && !(1e-4..1e16).contains(&magnitude) {
        let s = format!("{f:e}");
        let (mantissa, exponent) = s.split_once('e').unwrap_or((&s, "0"));
        let exponent: i32 = exponent.parse().unwrap_or(0);
        return format!(
            "{mantissa}e{}{:02}",
            if exponent < 0 { '-' } else { '+' },
            exponent.abs()
        );
    }
    let s = format!("{f}");
    if s.contains('.') { s } else { format!("{s}.0") }
}

/// `format % values`.
pub(crate) fn percent(i: &mut Interpreter, format: &str, values: &Value) -> Outcome {
    let mapping = matches!(values, Value::Map(_));
    let mut positional: Vec<Value> = match values {
        Value::Tuple(t) => t.to_vec(),
        other => vec![other.clone()],
    };
    positional.reverse();
    let mut out = String::with_capacity(format.len());
    let chars: Vec<char> = format.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        at += 1;
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut key = None;
        if chars.get(at) == Some(&'(') {
            let end = chars[at..].iter().position(|&c| c == ')').map(|p| p + at);
            let Some(end) = end else {
                return Err(fail(i, ErrorKind::Value, "incomplete format key"));
            };
            key = Some(chars[at + 1..end].iter().collect::<String>());
            at = end + 1;
        }
        let mut spec = String::new();
        while at < chars.len() && "-+ #0123456789.*".contains(chars[at]) {
            spec.push(chars[at]);
            at += 1;
        }
        let Some(&conversion) = chars.get(at) else {
            return Err(fail(i, ErrorKind::Value, "incomplete format"));
        };
        at += 1;
        if conversion == '%' {
            out.push('%');
            continue;
        }
        // A `*` width or precision is the next argument: an integer, a
        // negative width aligning left.
        if spec.contains('*') {
            let mut filled = String::new();
            let mut precision = false;
            for c in spec.chars() {
                if c == '.' {
                    precision = true;
                }
                if c != '*' {
                    filled.push(c);
                    continue;
                }
                // An object of a class deriving from int is the int it keeps.
                let given = positional.pop().map(|v| match &v {
                    Value::Object(o)
                        if matches!(
                            o.class.member("$builtin"),
                            Some(Value::Native(b)) if &*b.name == "int"
                        ) =>
                    {
                        o.fields
                            .borrow()
                            .get_str(crate::library::builtins::WRAPPED)
                            .unwrap_or_else(|| v.clone())
                    }
                    _ => v,
                });
                let n = match given {
                    Some(Value::Int(n)) if !mapping => n,
                    Some(Value::Bool(b)) if !mapping => i128::from(b),
                    Some(_) => return Err(fail(i, ErrorKind::Type, "* wants int")),
                    None => {
                        return Err(fail(
                            i,
                            ErrorKind::Type,
                            "not enough arguments for format string",
                        ));
                    }
                };
                if precision {
                    filled.push_str(&n.max(0).to_string());
                } else {
                    if n < 0 {
                        filled.insert(0, '-');
                    }
                    filled.push_str(&n.unsigned_abs().to_string());
                }
            }
            spec = filled;
        }
        let value = match (&key, values) {
            (Some(k), Value::Map(m)) => match m.borrow().get_str(k) {
                Some(v) => v,
                None => return Err(fail(i, ErrorKind::Key, k)),
            },
            _ if mapping && positional.len() == 1 => positional[0].clone(),
            _ => match positional.pop() {
                Some(v) => v,
                None => {
                    return Err(fail(
                        i,
                        ErrorKind::Type,
                        "not enough arguments for format string",
                    ));
                }
            },
        };
        let (flags, width, precision) = percent_spec(&spec);
        let mut align = '>';
        let mut fill = ' ';
        let mut sign = "";
        let mut alternate = false;
        for f in flags.chars() {
            match f {
                '-' => align = '<',
                '0' => fill = '0',
                '+' => sign = "+",
                ' ' => sign = " ",
                '#' => alternate = true,
                _ => {}
            }
        }
        if align == '<' {
            fill = ' ';
        }
        let kind = match conversion {
            's' => 's',
            'r' | 'a' => 'r',
            'i' | 'u' => 'd',
            other => other,
        };
        let piece = Spec {
            fill,
            align: Some(if fill == '0' { '=' } else { align }),
            sign: if sign.is_empty() {
                '-'
            } else {
                sign.chars().next().unwrap_or('-')
            },
            alternate,
            width,
            grouping: None,
            precision,
            kind: Some(kind),
        };
        out.push_str(&apply(i, &value, &piece)?);
    }
    if !mapping && !positional.is_empty() {
        return Err(fail(
            i,
            ErrorKind::Type,
            "not all arguments converted during string formatting",
        ));
    }
    Ok(Value::str(out))
}

fn percent_spec(spec: &str) -> (String, usize, Option<usize>) {
    let flags: String = spec.chars().take_while(|c| "-+ #0".contains(*c)).collect();
    let rest = &spec[flags.len()..];
    let (width, precision) = match rest.split_once('.') {
        Some((w, p)) => (w, Some(p.parse().unwrap_or(0))),
        None => (rest, None),
    };
    (flags, width.parse().unwrap_or(0), precision)
}

fn parse_spec(spec: &str) -> Option<Spec> {
    let chars: Vec<char> = spec.chars().collect();
    let mut at = 0;
    let mut fill = ' ';
    let mut align = None;
    if chars.len() >= 2 && "<>^=".contains(chars[1]) {
        fill = chars[0];
        align = Some(chars[1]);
        at = 2;
    } else if !chars.is_empty() && "<>^=".contains(chars[0]) {
        align = Some(chars[0]);
        at = 1;
    }
    let mut sign = '-';
    if at < chars.len() && "+- ".contains(chars[at]) {
        sign = chars[at];
        at += 1;
    }
    let mut alternate = false;
    if chars.get(at) == Some(&'#') {
        alternate = true;
        at += 1;
    }
    if chars.get(at) == Some(&'0') {
        if align.is_none() {
            fill = '0';
            align = Some('=');
        }
        at += 1;
    }
    let mut width = String::new();
    while at < chars.len() && chars[at].is_ascii_digit() {
        width.push(chars[at]);
        at += 1;
    }
    let mut grouping = None;
    if at < chars.len() && (chars[at] == ',' || chars[at] == '_') {
        grouping = Some(chars[at]);
        at += 1;
    }
    let mut precision = None;
    if chars.get(at) == Some(&'.') {
        at += 1;
        let mut p = String::new();
        while at < chars.len() && chars[at].is_ascii_digit() {
            p.push(chars[at]);
            at += 1;
        }
        precision = Some(p.parse().ok()?);
    }
    let kind = chars.get(at).copied();
    if kind.is_some() {
        at += 1;
    }
    if at != chars.len() {
        return None;
    }
    Some(Spec {
        fill,
        align,
        sign,
        alternate,
        width: width.parse().unwrap_or(0),
        grouping,
        precision,
        kind,
    })
}

/// `format(value, spec)`.
pub(crate) fn format_value(
    i: &mut Interpreter,
    value: &Value,
    spec: &str,
) -> Result<String, Exception> {
    if let Value::Object(o) = value
        && let Some(f @ Value::Function(_)) = o.class.member("__format__")
    {
        let s = i.call(&f, Arguments::new(vec![value.clone(), Value::str(spec)]))?;
        return py_str(i, &s);
    }
    // No specifier is `str`: `True`, where one formats a bool as a number.
    if spec.is_empty() {
        return py_str(i, value);
    }
    let Some(spec) = parse_spec(spec) else {
        return Err(fail(
            i,
            ErrorKind::Value,
            format!("invalid format specifier {spec:?}"),
        ));
    };
    apply(i, value, &spec)
}

fn apply(i: &mut Interpreter, value: &Value, spec: &Spec) -> Result<String, Exception> {
    let numeric = matches!(value, Value::Int(_) | Value::Float(_) | Value::Bool(_));
    let body = match spec.kind {
        Some('s') | None if !numeric || spec.kind == Some('s') => {
            let mut s = py_str(i, value)?;
            if let Some(p) = spec.precision {
                s = s.chars().take(p).collect();
            }
            s
        }
        Some('r') => py_repr(i, value)?,
        Some('c') => {
            let n = integer(i, value)?;
            let character = char::from_u32(n as u32)
                .map(String::from)
                .unwrap_or_default();
            return Ok(pad("", &character, spec, Side::Right));
        }
        Some(kind @ ('d' | 'n' | 'x' | 'X' | 'o' | 'b')) => {
            let n = match value {
                Value::Float(f) if kind == 'd' => f.trunc() as i128,
                _ => integer(i, value)?,
            };
            let digits = match kind {
                'x' => format!("{:x}", n.unsigned_abs()),
                'X' => format!("{:X}", n.unsigned_abs()),
                'o' => format!("{:o}", n.unsigned_abs()),
                'b' => format!("{:b}", n.unsigned_abs()),
                _ => group(&n.unsigned_abs().to_string(), spec.grouping),
            };
            let prefix = match (spec.alternate, kind) {
                (true, 'x') => "0x",
                (true, 'X') => "0X",
                (true, 'o') => "0o",
                (true, 'b') => "0b",
                _ => "",
            };
            // The base prefix goes with the sign, so `=` padding (and a
            // leading `0` width) comes after it: `0x00ff`.
            return Ok(pad(
                &format!("{}{prefix}", signed(n < 0, spec.sign)),
                &digits,
                spec,
                Side::Right,
            ));
        }
        Some('f' | 'F' | 'e' | 'E' | 'g' | 'G' | '%') | None => {
            let f = float(i, value)?;
            if spec.kind.is_none() {
                // A number with no type: as str, but padded as a number.
                let s = match value {
                    Value::Float(_) => float_repr(f.abs()),
                    _ => group(
                        &integer(i, value)?.unsigned_abs().to_string(),
                        spec.grouping,
                    ),
                };
                return Ok(pad(&signed(f < 0.0, spec.sign), &s, spec, Side::Right));
            }
            let kind = spec.kind.unwrap_or('g');
            let precision = spec.precision.unwrap_or(6);
            let magnitude = f.abs();
            let digits = match kind {
                'f' | 'F' => group_float(&format!("{magnitude:.precision$}"), spec.grouping),
                'e' | 'E' => {
                    let s = format!("{magnitude:.precision$e}");
                    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
                    let e: i32 = e.parse().unwrap_or(0);
                    let s = format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
                    if kind == 'E' { s.to_uppercase() } else { s }
                }
                '%' => format!("{:.precision$}%", magnitude * 100.0),
                _ => general(
                    magnitude,
                    spec.precision.unwrap_or(6).max(1),
                    spec.alternate,
                ),
            };
            return Ok(pad(&signed(f < 0.0, spec.sign), &digits, spec, Side::Right));
        }
        Some(other) => {
            return Err(fail(
                i,
                ErrorKind::Value,
                format!("unknown format code {other:?}"),
            ));
        }
    };
    Ok(pad("", &body, spec, Side::Left))
}

fn signed(negative: bool, sign: char) -> String {
    match (negative, sign) {
        (true, _) => "-".into(),
        (false, '+') => "+".into(),
        (false, ' ') => " ".into(),
        _ => String::new(),
    }
}

/// `%g`: fixed or exponent notation, whichever is shorter for the precision.
fn general(f: f64, precision: usize, alternate: bool) -> String {
    if f == 0.0 {
        return "0".into();
    }
    let exponent = f.log10().floor() as i32;
    if exponent < -4 || exponent >= precision as i32 {
        let p = precision - 1;
        let s = format!("{f:.p$e}");
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        let m = if alternate {
            m.to_string()
        } else {
            trim_zeros(m)
        };
        let e: i32 = e.parse().unwrap_or(0);
        format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
    } else {
        let p = (precision as i32 - 1 - exponent).max(0) as usize;
        let s = format!("{f:.p$}");
        if alternate { s } else { trim_zeros(&s) }
    }
}

fn trim_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

fn group(digits: &str, separator: Option<char>) -> String {
    let Some(separator) = separator else {
        return digits.to_string();
    };
    let mut out = String::new();
    for (n, c) in digits.chars().enumerate() {
        if n > 0 && (digits.len() - n).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

fn group_float(s: &str, separator: Option<char>) -> String {
    match s.split_once('.') {
        Some((whole, fraction)) => format!("{}.{fraction}", group(whole, separator)),
        None => group(s, separator),
    }
}

/// `sign` and `body` in the width `spec` asks for, on the side it says
/// or else on `side`: a number's own is the right, a string's the left.
fn pad(sign: &str, body: &str, spec: &Spec, side: Side) -> String {
    let length = sign.chars().count() + body.chars().count();
    if length >= spec.width {
        return format!("{sign}{body}");
    }
    let padding = spec.width - length;
    let fill = |n: usize| spec.fill.to_string().repeat(n);
    let own = match side {
        Side::Left => '<',
        Side::Right => '>',
    };
    match spec.align.unwrap_or(own) {
        '>' => format!("{}{sign}{body}", fill(padding)),
        '^' => format!(
            "{}{sign}{body}{}",
            fill(padding / 2),
            fill(padding - padding / 2)
        ),
        '=' => format!("{sign}{}{body}", fill(padding)),
        _ => format!("{sign}{body}{}", fill(padding)),
    }
}

/// `template.format(*args, **kwargs)`.
pub(crate) fn str_format(i: &mut Interpreter, template: &str, a: &Arguments) -> Outcome {
    let mut out = String::new();
    let chars: Vec<char> = template.chars().collect();
    let mut at = 0;
    let mut next = 0;
    while at < chars.len() {
        let c = chars[at];
        if c == '{' && chars.get(at + 1) == Some(&'{') {
            out.push('{');
            at += 2;
            continue;
        }
        if c == '}' && chars.get(at + 1) == Some(&'}') {
            out.push('}');
            at += 2;
            continue;
        }
        if c != '{' {
            out.push(c);
            at += 1;
            continue;
        }
        let mut depth = 1;
        let mut end = at + 1;
        while end < chars.len() {
            match chars[end] {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            end += 1;
        }
        if end >= chars.len() {
            return Err(fail(i, ErrorKind::Value, "a single '{' in a format string"));
        }
        let field: String = chars[at + 1..end].iter().collect();
        at = end + 1;
        let (field, spec) = match field.split_once(':') {
            Some((f, s)) => (f.to_string(), s.to_string()),
            None => (field, String::new()),
        };
        let (field, conversion) = match field.split_once('!') {
            Some((f, c)) => (f.to_string(), Some(c.to_string())),
            None => (field, None),
        };
        // The field's first part names an argument; the rest reach into it.
        let split = field.find(['.', '[']).unwrap_or(field.len());
        let (head, mut rest) = field.split_at(split);
        let mut value = if head.is_empty() {
            let v = a.positional.get(next).cloned();
            next += 1;
            v
        } else if let Ok(n) = head.parse::<usize>() {
            a.positional.get(n).cloned()
        } else {
            a.keyword(head).cloned()
        }
        .ok_or_else(|| fail(i, ErrorKind::Key, format!("format field {head:?}")))?;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('.') {
                let end = after.find(['.', '[']).unwrap_or(after.len());
                value = i.member(&value, &after[..end])?;
                rest = &after[end..];
            } else if let Some(after) = rest.strip_prefix('[') {
                let end = after.find(']').unwrap_or(after.len());
                let key = &after[..end];
                let key = match key.parse::<i128>() {
                    Ok(n) => Value::Int(n),
                    Err(_) => Value::str(key),
                };
                value = i.index(&value, &key)?;
                rest = after.get(end + 1..).unwrap_or("");
            } else {
                break;
            }
        }
        let value = match conversion.as_deref() {
            Some("r") | Some("a") => Value::str(py_repr(i, &value)?),
            Some("s") => Value::str(py_str(i, &value)?),
            _ => value,
        };
        // A spec can hold nested fields: `{:{width}}`.
        let spec = if spec.contains('{') {
            let Value::Str(s) = str_format(i, &spec, a)? else {
                unreachable!()
            };
            s.to_string()
        } else {
            spec
        };
        out.push_str(&format_value(i, &value, &spec)?);
    }
    Ok(Value::str(out))
}

/// The `$format` the lowering calls for an f-string interpolation.
pub(crate) fn interpolate(i: &mut Interpreter, a: &Arguments) -> Outcome {
    let value = a.positional.first().cloned().unwrap_or(Value::None);
    let conversion = match a.positional.get(1) {
        Some(v) => text(i, v)?.to_string(),
        None => String::new(),
    };
    let spec = match a.positional.get(2) {
        Some(v) => text(i, v)?.to_string(),
        None => String::new(),
    };
    let value = match conversion.as_str() {
        "r" | "a" => Value::str(py_repr(i, &value)?),
        "s" => Value::str(py_str(i, &value)?),
        _ => value,
    };
    Ok(Value::str(format_value(i, &value, &spec)?))
}
