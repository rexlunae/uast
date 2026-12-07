//! How Python shows values: `str`, `repr`, `%` formatting and format specs.

use crate::library::builtins::raise;
use crate::library::exception_class::ExceptionClass;
use crate::library::exception_family::ExceptionFamily;
use crate::library::formatted::Formatted;
use crate::library::helpers::{Outcome, fail, float, integer, text};
use crate::library::hidden_member::HiddenMember;
use crate::library::numbering::Numbering;
use crate::library::py_set::PySet;
use crate::library::side::Side;
use crate::library::spec::Spec;
use crate::library::sys_module::class_name;
use std::cell::RefCell;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Map, Value};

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
                // An OS error with its number and message, and the files
                // it was about, as Python shows it.
                if crate::library::exceptions::os_error(&o.class) {
                    // What the error itself holds, which is what it was
                    // given or has been set since: a number or a message
                    // that is `None` is shown so.
                    let held = |name: &str| o.fields.borrow().get_str(name);
                    if let (Some(number), Some(message)) = (held("errno"), held("strerror")) {
                        let mut shown =
                            format!("[Errno {}] {}", py_str(i, &number)?, py_str(i, &message)?);
                        if let Some(file) = held("filename") {
                            shown.push_str(&format!(": {}", py_repr(i, &file)?));
                            if let Some(other) = held("filename2") {
                                shown.push_str(&format!(" -> {}", py_repr(i, &other)?));
                            }
                        }
                        return Ok(shown);
                    }
                }
                let family = ExceptionFamily::of(&o.class);
                if let Some(shown) = family.and_then(|family| unicode_error(i, o, family)) {
                    return Ok(shown);
                }
                // An ImportError says its message, where that is text.
                if family == Some(ExceptionFamily::Import)
                    && let Some(Value::Str(message)) = o.fields.borrow().get_str("msg")
                {
                    return Ok(message.to_string());
                }
                let args = o.fields.borrow().get_str("args");
                return match args {
                    // A missing key is shown as its repr, as Python does.
                    Some(Value::Tuple(t))
                        if t.len() == 1 && family == Some(ExceptionFamily::Key) =>
                    {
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

/// What a Unicode error given its parts says, as CPython words it: the
/// one character or byte it is about, or the positions of several.
fn unicode_error(
    i: &mut Interpreter,
    o: &uast_eval::Object,
    family: ExceptionFamily,
) -> Option<String> {
    if family.unicode_fields().is_empty() {
        return None;
    }
    let fields = o.fields.borrow();
    let held = |name: &str| fields.get_str(name);
    let (Some(Value::Int(start)), Some(Value::Int(end)), Some(Value::Str(reason))) =
        (held("start"), held("end"), held("reason"))
    else {
        return None;
    };
    let object = held("object")?;
    // A subclass's object is read for what it holds.
    let object = match object {
        Value::Str(_) | Value::Bytes(_) => object,
        other => i.host().unwrap(&other).unwrap_or(other),
    };
    let encoding = match (family, held("encoding")) {
        (ExceptionFamily::UnicodeTranslate, _) => String::new(),
        (_, Some(Value::Str(encoding))) => format!("'{encoding}' codec "),
        _ => return None,
    };
    let verb = match family {
        ExceptionFamily::UnicodeEncode => "encode",
        ExceptionFamily::UnicodeDecode => "decode",
        _ => "translate",
    };
    let at = usize::try_from(start).ok();
    let one = end == start + 1;
    let item = match (&object, at) {
        (Value::Bytes(bytes), Some(at)) if one => {
            bytes.get(at).map(|byte| format!("byte 0x{byte:02x}"))
        }
        (Value::Str(text), Some(at)) if one => text.chars().nth(at).map(|c| {
            let c = c as u32;
            match c {
                0..=0xff => format!("character '\\x{c:02x}'"),
                0x100..=0xffff => format!("character '\\u{c:04x}'"),
                _ => format!("character '\\U{c:08x}'"),
            }
        }),
        _ => None,
    };
    let what = match family {
        ExceptionFamily::UnicodeDecode => "bytes",
        _ => "characters",
    };
    Some(match item {
        Some(item) => format!("{encoding}can't {verb} {item} in position {start}: {reason}"),
        None => format!(
            "{encoding}can't {verb} {what} in position {start}-{}: {reason}",
            end - 1
        ),
    })
}

pub(crate) fn is_exception(v: &Value) -> bool {
    match v {
        Value::Object(o) => ExceptionFamily::of(&o.class).is_some(),
        _ => false,
    }
}

/// `repr(value)`.
pub(crate) fn py_repr(i: &mut Interpreter, v: &Value) -> Result<String, Exception> {
    // A container that holds itself is written `[...]` or `{...}` where
    // it comes again.
    let container = match v {
        Value::List(_) => Some("[...]"),
        Value::Map(_) => Some("{...}"),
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
                // A tuple another type's `__new__` made of this type may
                // have more or fewer values than the type has fields,
                // which CPython's `'P(x=%r, y=%r)' % self` refuses.
                let refused = match t.len().cmp(&shape.fields.len()) {
                    std::cmp::Ordering::Less => Some("not enough arguments for format string"),
                    std::cmp::Ordering::Greater => {
                        Some("not all arguments converted during string formatting")
                    }
                    std::cmp::Ordering::Equal => None,
                };
                if let Some(message) = refused {
                    return Err(fail(i, ErrorKind::Type, message));
                }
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
        // A named tuple type is a class of the module that made it.
        Value::Native(n) if crate::library::named_tuples::is_type(n) => {
            match n.fields.borrow().get_str("__module__") {
                Some(Value::Str(module)) if &*module != "builtins" => {
                    format!("<class '{module}.{}'>", n.name)
                }
                _ => format!("<class '{}'>", n.name),
            }
        }
        // Python's own types print as classes do.
        Value::Native(n) if crate::library::builtins::is_builtin_type(n) => {
            format!("<class '{}'>", n.name)
        }
        Value::Native(n) => format!("<built-in function {}>", n.name),
        Value::Method(_) => "<bound method>".into(),
        Value::Class(c) => format!("<class '{}'>", crate::library::type_name::of_class(c)),
        Value::Object(o) => {
            if let Some(f @ Value::Function(_)) = o.class.member("__repr__") {
                let s = i.call(&f, Arguments::new(vec![v.clone()]))?;
                return py_str(i, &s);
            }
            if let Some(inner) = i.host().unwrap(v) {
                return py_repr(i, &inner);
            }
            // An object of a class deriving from ModuleType is a module.
            if crate::library::builtins::is_module_object(i, v) {
                return module_repr(i, &o.fields);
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
                let elements = match keys.is_empty() {
                    true => None,
                    false => Some(format!("{{{}}}", reprs(i, &keys)?)),
                };
                return Ok(match (set.frozen, elements) {
                    (false, None) => "set()".into(),
                    (false, Some(elements)) => elements,
                    (true, None) => "frozenset()".into(),
                    (true, Some(elements)) => format!("frozenset({elements})"),
                });
            }
            // An iterator of one of Python's own types, and a generator,
            // are named by their type and where they are.
            if let Some(name) = crate::library::builtins::lazy_kind(v) {
                return Ok(format!("<{name} object at {:#x}>", v.identity()));
            }
            if let Some(generator) = v.opaque::<uast_eval::Generator>() {
                return Ok(format!(
                    "<generator object {} at {:#x}>",
                    generator.name,
                    v.identity()
                ));
            }
            if v.opaque::<crate::library::not_implemented::NotImplemented>()
                .is_some()
            {
                return Ok("NotImplemented".into());
            }
            "<object>".into()
        }
    })
}

/// A module as CPython's `repr` names it (importlib's `_module_repr`).
/// A module met again while its own repr is written (as its spec's
/// loader, its loader or its file) is refused, as the recursion through
/// `_module_repr` ends in CPython.
fn module_repr(i: &mut Interpreter, module: &RefCell<Map>) -> Result<String, Exception> {
    let id = std::ptr::from_ref(module) as usize;
    if MODULE_REPRS.with(|r| r.borrow().contains(&id)) {
        return Err(raise(
            i,
            ExceptionClass::RecursionError,
            vec![Value::str("maximum recursion depth exceeded")],
        ));
    }
    MODULE_REPRS.with(|r| r.borrow_mut().push(id));
    let result = module_repr_once(i, module);
    MODULE_REPRS.with(|r| r.borrow_mut().retain(|&x| x != id));
    result
}

thread_local! {
    /// The modules whose repr is being written, by the address of their
    /// namespace, outermost first.
    static MODULE_REPRS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// A module named from its spec when it has one that is true, else from
/// its attributes: by the file it was loaded from, by its loader, alone
/// when its loader is None (as `types.ModuleType` makes it), or as built
/// in when it has no loader (as the interpreter's own modules have none,
/// where CPython's spec names `sys` so).
fn module_repr_once(i: &mut Interpreter, module: &RefCell<Map>) -> Result<String, Exception> {
    let (spec, name, file, loader) = {
        let module = module.borrow();
        (
            module.get_str("__spec__"),
            module.get_str("__name__"),
            module.get_str("__file__"),
            module.get_str("__loader__"),
        )
    };
    if let Some(spec) = spec
        && i.truth(&spec)?
    {
        return spec_repr(i, &spec);
    }
    // Each as its own repr gives it, whatever it is (a string of a
    // class deriving from `str` among them).
    let name = match name {
        Some(name) => py_repr(i, &name)?,
        None => quote("?"),
    };
    Ok(match (file, loader) {
        (Some(file), _) => format!("<module {name} from {}>", py_repr(i, &file)?),
        (_, Some(Value::None)) => format!("<module {name}>"),
        (_, Some(loader)) => format!("<module {name} ({})>", py_repr(i, &loader)?),
        (_, None) => format!("<module {name} (built-in)>"),
    })
}

/// A module as CPython names it from its spec (importlib's
/// `_module_repr_from_spec`): by its name, and where it was found or
/// what loaded it.
fn spec_repr(i: &mut Interpreter, spec: &Value) -> Result<String, Exception> {
    let given = i.member(spec, "name")?;
    let name = match &given {
        Value::None => quote("?"),
        named => py_repr(i, named)?,
    };
    let origin = i.member(spec, "origin")?;
    if matches!(origin, Value::None) {
        let loader = i.member(spec, "loader")?;
        return Ok(match loader {
            Value::None => format!("<module {name}>"),
            loader => format!("<module {name} ({})>", py_repr(i, &loader)?),
        });
    }
    let located = i.member(spec, "has_location")?;
    if i.truth(&located)? {
        Ok(format!("<module {name} from {}>", py_repr(i, &origin)?))
    } else {
        let named = py_repr(i, &given)?;
        Ok(format!("<module {named} ({})>", py_str(i, &origin)?))
    }
}

fn reprs(i: &mut Interpreter, items: &[Value]) -> Result<String, Exception> {
    let mut parts = Vec::with_capacity(items.len());
    for item in items {
        parts.push(py_repr(i, item)?);
    }
    Ok(parts.join(", "))
}

/// A string as Python's `repr` writes it.
/// `ascii(value)`: its `repr`, with each character outside ASCII escaped.
pub(crate) fn py_ascii(i: &mut Interpreter, v: &Value) -> Result<String, Exception> {
    let shown = py_repr(i, v)?;
    let mut out = String::with_capacity(shown.len());
    for c in shown.chars() {
        match u32::from(c) {
            point if c.is_ascii() => out.push(char::from(point as u8)),
            point @ ..=0xff => out.push_str(&format!("\\x{point:02x}")),
            point @ ..=0xffff => out.push_str(&format!("\\u{point:04x}")),
            point => out.push_str(&format!("\\U{point:08x}")),
        }
    }
    Ok(out)
}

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
    Ok(Value::str(percent_text(i, format, values, false)?))
}

/// `format % values` with `format` bytes (PEP 461): `%s` and `%b` take
/// bytes-like values and insert their bytes, `%r` and `%a` the value's
/// ASCII repr, `%c` an int below 256 or one byte, and numbers are written
/// in ASCII. The bytes are carried through as the characters U+0000 to
/// U+00FF, one for each byte.
pub(crate) fn percent_bytes(i: &mut Interpreter, format: &[u8], values: &Value) -> Outcome {
    let format: String = format.iter().map(|&b| char::from(b)).collect();
    let text = percent_text(i, &format, values, true)?;
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match u8::try_from(u32::from(c)) {
            Ok(b) => out.push(b),
            Err(_) => {
                return Err(fail(
                    i,
                    ErrorKind::Runtime,
                    "bytes formatting gave a character above U+00FF",
                ));
            }
        }
    }
    Ok(Value::Bytes(out.into()))
}

/// A value as `%s`/`%b`/`%c` of bytes formatting insert it: its bytes as
/// the characters U+0000 to U+00FF.
fn bytes_piece(i: &mut Interpreter, value: &Value, conversion: char) -> Result<Value, Exception> {
    let latin = |b: &[u8]| Value::str(b.iter().map(|&b| char::from(b)).collect::<String>());
    if conversion == 'c' {
        // One byte (bytes or a bytearray), or a whole number: an int, a
        // bool, an instance of a class deriving from int, or an object
        // whose `__index__` gives one.
        let one = match value {
            Value::Bytes(b) => Some(b.clone()),
            _ if crate::library::bytes_methods::is_bytearray(value) => {
                crate::library::bytes_methods::buffer_bytes(i, value)?
            }
            Value::Object(_) => match i.host().unwrap(value) {
                Some(Value::Bytes(b)) => Some(b),
                _ => None,
            },
            _ => None,
        };
        let number = if one.is_none() && crate::library::helpers::indexes(i, value) {
            Some(crate::library::sys_module::index(i, value)?)
        } else {
            None
        };
        return match (one, number) {
            (Some(b), _) if b.len() == 1 => Ok(latin(&b)),
            (None, Some(n)) if (0..256).contains(&n) => Ok(latin(&[n as u8])),
            (None, Some(_)) => Err(fail(i, ErrorKind::Overflow, "%c arg not in range(256)")),
            _ => Err(fail(
                i,
                ErrorKind::Type,
                "%c requires an integer in range(256) or a single byte",
            )),
        };
    }
    // Bytes are themselves, whatever a class deriving from `bytes` says
    // its `__bytes__` are, as CPython reads them.
    if let Some(Value::Bytes(b)) = i.host().unwrap(value) {
        return Ok(latin(&b));
    }
    // A buffer (bytearray, memoryview, array) is read, whatever a class
    // deriving from it says its `__bytes__` are, and however its bytes
    // lie; anything else is asked.
    if let Some(bytes) = crate::library::bytes_methods::buffer_gathered(i, value)? {
        return Ok(latin(&bytes));
    }
    match value {
        Value::Bytes(b) => Ok(latin(b)),
        Value::Object(o) if o.class.member("__bytes__").is_some() => {
            let bytes = crate::library::bytes_methods::bytes_of(i, value)?;
            Ok(latin(&bytes))
        }
        other => match crate::library::bytes_methods::bytes_like(i, other)? {
            Some(bytes) => Ok(latin(&bytes)),
            None => {
                let class = crate::library::sys_module::class_name(i, other);
                Err(fail(
                    i,
                    ErrorKind::Type,
                    format!(
                        "%b requires a bytes-like object, or an object that implements \
                         __bytes__, not '{class}'"
                    ),
                ))
            }
        },
    }
}

/// `format % values`, of a string, or of bytes carried as characters
/// below U+0100 when `bytes`.
fn percent_text(
    i: &mut Interpreter,
    format: &str,
    values: &Value,
    bytes: bool,
) -> Result<String, Exception> {
    // What `%(key)` looks its keys up in, as CPython decides it: anything
    // that can be subscripted (a dict, a list, bytes, an object whose
    // class has `__getitem__`) but a tuple or a string, and in bytes
    // formatting bytes or a bytearray, of a class deriving from them or
    // not. A string that only has a `__getitem__` of its own is formatted.
    let own = i.host().unwrap(values);
    let kind = own.as_ref().unwrap_or(values);
    let mapping = match kind {
        Value::Tuple(_) | Value::Str(_) => false,
        Value::Bytes(_) => !bytes,
        Value::Map(_) | Value::List(_) => true,
        _ if bytes && crate::library::bytes_methods::is_bytearray(values) => false,
        // Anything else by its own class: an object of a class deriving
        // from `int` that has a `__getitem__` of its own is a mapping, and
        // a class whose metaclass has one (an enum), but not a class that
        // only has `__class_getitem__`.
        _ => match values {
            Value::Object(o) => o.class.member("__getitem__").is_some(),
            Value::Class(c) => matches!(
                c.member(HiddenMember::Metaclass.key()),
                Some(Value::Class(meta)) if meta.member("__getitem__").is_some()
            ),
            _ => false,
        },
    };
    // The items of a tuple, of a class deriving from `tuple` too, are the
    // values; anything else is the one value.
    let mut positional: Vec<Value> = match kind {
        Value::Tuple(t) => t.to_vec(),
        _ => vec![values.clone()],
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
        // `%%` is a `%`, right after the first only.
        if chars.get(at) == Some(&'%') {
            out.push('%');
            at += 1;
            continue;
        }
        if chars.get(at) == Some(&'(') {
            // Only a mapping has keys to look up.
            if !mapping {
                return Err(fail(i, ErrorKind::Type, "format requires a mapping"));
            }
            // The key runs to the parenthesis that balances the first, so
            // that it may hold parentheses of its own (`%((a))s`).
            let mut depth = 0usize;
            let end = chars[at..].iter().position(|&c| {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                depth == 0
            });
            let Some(end) = end.map(|p| p + at) else {
                return Err(fail(i, ErrorKind::Value, "incomplete format key"));
            };
            let key: String = chars[at + 1..end].iter().collect();
            at = end + 1;
            // Looked up at once, before the rest of the conversion is
            // read, as CPython does. What the key names is then the one
            // value left, for a `*` width as for the conversion: one
            // without a key after it has nothing to take.
            positional = vec![keyed(i, values, &key, bytes)?];
        }
        // Flags, then a width and a precision, each digits or `*` for the
        // next value, then one length (`h`, `l` or `L`), which changes
        // nothing: a second is the conversion, and unknown.
        let mut spec = String::new();
        while let Some(&flag) = chars.get(at)
            && "-+ #0".contains(flag)
        {
            spec.push(flag);
            at += 1;
        }
        if chars.get(at) == Some(&'*') {
            at += 1;
            // A negative width aligns left.
            let n = star(i, &mut positional)?;
            if n < 0 {
                spec.insert(0, '-');
            }
            spec.push_str(&n.unsigned_abs().to_string());
        } else {
            while let Some(&digit) = chars.get(at)
                && digit.is_ascii_digit()
            {
                spec.push(digit);
                at += 1;
            }
        }
        if chars.get(at) == Some(&'.') {
            spec.push('.');
            at += 1;
            if chars.get(at) == Some(&'*') {
                at += 1;
                let n = star(i, &mut positional)?;
                spec.push_str(&n.max(0).to_string());
            } else {
                while let Some(&digit) = chars.get(at)
                    && digit.is_ascii_digit()
                {
                    spec.push(digit);
                    at += 1;
                }
            }
        }
        if matches!(chars.get(at), Some('h' | 'l' | 'L')) {
            at += 1;
        }
        let Some(&conversion) = chars.get(at) else {
            return Err(fail(i, ErrorKind::Value, "incomplete format"));
        };
        let place = at;
        at += 1;
        // The value is taken before the conversion is known, as CPython
        // takes it: `'%z' % ()` has too few values.
        let Some(value) = positional.pop() else {
            return Err(fail(
                i,
                ErrorKind::Type,
                "not enough arguments for format string",
            ));
        };
        let known = matches!(
            conversion,
            's' | 'r'
                | 'a'
                | 'c'
                | 'd'
                | 'i'
                | 'u'
                | 'o'
                | 'x'
                | 'X'
                | 'e'
                | 'E'
                | 'f'
                | 'F'
                | 'g'
                | 'G'
        ) || (bytes && conversion == 'b');
        if !known {
            return Err(unsupported(i, conversion, place, bytes));
        }
        let (flags, width, precision) = percent_spec(&spec);
        // %c gives one character, whatever precision is asked for.
        let precision = if conversion == 'c' { None } else { precision };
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
        let (value, conversion) = match conversion {
            's' | 'b' | 'c' if bytes => (bytes_piece(i, &value, conversion)?, 's'),
            'r' | 'a' if bytes => (Value::str(py_ascii(i, &value)?), 's'),
            'a' => (Value::str(py_ascii(i, &value)?), 'a'),
            other => (value, other),
        };
        let kind = match conversion {
            's' | 'a' => 's',
            'r' => 'r',
            'i' | 'u' => 'd',
            other => other,
        };
        let piece = Spec {
            fill,
            align: Some(if fill == '0' { '=' } else { align }),
            sign: sign.chars().next(),
            no_negative_zero: false,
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
            if bytes {
                "not all arguments converted during bytes formatting"
            } else {
                "not all arguments converted during string formatting"
            },
        ));
    }
    Ok(out)
}

/// What the key `key` of a `%(key)` conversion names in the mapping
/// `values`, subscripted as Python subscripts it: bytes formatting looks
/// its keys up as bytes. What the mapping raises goes through
/// (`'%(a)s' % [1]`, a missing key's `KeyError`).
fn keyed(i: &mut Interpreter, values: &Value, key: &str, bytes: bool) -> Result<Value, Exception> {
    let key = if bytes {
        Value::Bytes(
            key.chars()
                .map(|c| c as u32 as u8)
                .collect::<Vec<_>>()
                .into(),
        )
    } else {
        Value::str(key)
    };
    i.index(values, &key)
}

/// The `*` of a width or a precision: the next value, which is an
/// integer, or an object of a class deriving from `int`.
fn star(i: &mut Interpreter, positional: &mut Vec<Value>) -> Result<i128, Exception> {
    let Some(given) = positional.pop() else {
        return Err(fail(
            i,
            ErrorKind::Type,
            "not enough arguments for format string",
        ));
    };
    // Only what a class deriving from `int` keeps: a field of the same
    // name that a program set on its own object is no int.
    let given = match &given {
        Value::Object(o)
            if matches!(
                o.class.member(HiddenMember::Builtin.key()),
                Some(Value::Native(b)) if crate::library::builtin_type::BuiltinType::Int.is(&b)
            ) =>
        {
            i.host().unwrap(&given).unwrap_or(given)
        }
        _ => given,
    };
    match given {
        Value::Int(n) => Ok(n),
        Value::Bool(b) => Ok(i128::from(b)),
        _ => Err(fail(i, ErrorKind::Type, "* wants int")),
    }
}

/// CPython's refusal of the conversion `conversion` at `place` in the
/// format, which it knows nothing of. Bytes formatting shows the byte
/// itself, and above 0x7f fails to (a signed `char` in CPython).
fn unsupported(i: &mut Interpreter, conversion: char, place: usize, bytes: bool) -> Exception {
    let code = conversion as u32;
    if bytes && code > 0x7f {
        return fail(
            i,
            ErrorKind::Overflow,
            "character argument not in range(0x110000)",
        );
    }
    let shown = if bytes || (31..=126).contains(&code) {
        conversion
    } else {
        '?'
    };
    fail(
        i,
        ErrorKind::Value,
        format!("unsupported format character '{shown}' ({code:#x}) at index {place}"),
    )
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

/// `format(value, spec)`.
pub(crate) fn format_value(
    i: &mut Interpreter,
    value: &Value,
    spec: &str,
) -> Result<String, Exception> {
    if let Value::Object(o) = value
        && let Some(f @ Value::Function(_)) = o.class.member("__format__")
    {
        let formatted = i.call(&f, Arguments::new(vec![value.clone(), Value::str(spec)]))?;
        return match formatted {
            Value::Str(s) => Ok(s.to_string()),
            other => {
                let class = class_name(i, &other);
                Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("__format__ must return a str, not {class}"),
                ))
            }
        };
    }
    // No specifier is `str`: `True`, where one formats a bool as a number.
    if spec.is_empty() {
        return py_str(i, value);
    }
    // An object of a class deriving from `str`, `int` or `float` is
    // formatted as the value it keeps.
    let kept = i.host().unwrap(value);
    let shown = kept.as_ref().unwrap_or(value);
    let class = class_name(i, value);
    let Some(formatted) = Formatted::of(shown) else {
        return Err(fail(
            i,
            ErrorKind::Type,
            format!("unsupported format string passed to {class}.__format__"),
        ));
    };
    let spec = match Spec::parse(spec, formatted, &class) {
        Ok(spec) => spec,
        Err(message) => return Err(fail(i, ErrorKind::Value, message)),
    };
    if let Some(message) = spec.refusal(formatted, &class) {
        return Err(fail(i, ErrorKind::Value, message));
    }
    apply(i, shown, &spec)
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
            let character = match value {
                Value::Str(s) if s.chars().count() == 1 => s.to_string(),
                _ => {
                    let n = integer(i, value)?;
                    let Some(point) = u32::try_from(n).ok().filter(|n| *n < 0x11_0000) else {
                        return Err(fail(
                            i,
                            ErrorKind::Overflow,
                            "%c arg not in range(0x110000)",
                        ));
                    };
                    char::from_u32(point).map(String::from).unwrap_or_default()
                }
            };
            return Ok(pad("", &character, spec, Side::Right));
        }
        // A float's `n` is its `g`.
        Some(kind @ ('d' | 'n' | 'x' | 'X' | 'o' | 'b'))
            if kind != 'n' || !matches!(value, Value::Float(_)) =>
        {
            let n = match value {
                Value::Float(f) if kind == 'd' => f.trunc() as i128,
                _ => integer(i, value)?,
            };
            let magnitude = n.unsigned_abs();
            let digits = match kind {
                'x' => group(&format!("{magnitude:x}"), spec.grouping, 4),
                'X' => group(&format!("{magnitude:X}"), spec.grouping, 4),
                'o' => group(&format!("{magnitude:o}"), spec.grouping, 4),
                'b' => group(&format!("{magnitude:b}"), spec.grouping, 4),
                _ => group(&magnitude.to_string(), spec.grouping, 3),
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
            let sign = format!("{}{prefix}", signed(n < 0, spec.sign));
            let every = if matches!(kind, 'd' | 'n') { 3 } else { 4 };
            let digits = zero_filled(&digits, sign.len(), spec, every);
            return Ok(pad(&sign, &digits, spec, Side::Right));
        }
        Some('f' | 'F' | 'e' | 'E' | 'g' | 'G' | 'n' | '%') | None => {
            // An integer with no type is its digits, padded as a number.
            if spec.kind.is_none() && !matches!(value, Value::Float(_)) {
                let n = integer(i, value)?;
                let digits = group(&n.unsigned_abs().to_string(), spec.grouping, 3);
                let sign = signed(n < 0, spec.sign);
                let digits = zero_filled(&digits, sign.len(), spec, 3);
                return Ok(pad(&sign, &digits, spec, Side::Right));
            }
            // A percentage is the number a hundred times over, which can
            // be more than a float holds.
            let f = match (float(i, value)?, spec.kind) {
                (f, Some('%')) => f * 100.0,
                (f, _) => f,
            };
            let digits = float_digits(f.abs(), spec);
            // `z` takes the sign from a zero, also from one that is zero
            // only as far as it is shown.
            let zero = f.is_finite() && !digits.contains(|c: char| ('1'..='9').contains(&c));
            let negative = f.is_sign_negative() && !f.is_nan() && !(zero && spec.no_negative_zero);
            let sign = signed(negative, spec.sign);
            let digits = if f.is_finite() {
                let (whole, rest) = digits.split_at(whole_digits(&digits));
                let others = sign.len() + rest.chars().count();
                format!("{}{rest}", zero_filled(whole, others, spec, 3))
            } else {
                digits
            };
            return Ok(pad(&sign, &digits, spec, Side::Right));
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

/// The digits of the magnitude `f` as `spec` presents a float: no sign
/// and no padding. A percentage is given a hundred times over already.
fn float_digits(f: f64, spec: &Spec) -> String {
    let precision = spec.precision.unwrap_or(6);
    let digits = if !f.is_finite() {
        let name = if f.is_nan() { "nan" } else { "inf" };
        match spec.kind {
            Some('%') => format!("{name}%"),
            _ => name.to_string(),
        }
    } else {
        match spec.kind {
            // No type is `str`, or with a precision a `g` that keeps a
            // digit after the point.
            None => match spec.precision {
                None => float_repr(f),
                Some(precision) => general(f, precision.max(1), spec.alternate, true),
            },
            Some('f' | 'F') => format!("{f:.precision$}"),
            Some('e' | 'E') => exponent(&format!("{f:.precision$e}")),
            Some('%') => format!("{f:.precision$}%"),
            _ => general(f, precision.max(1), spec.alternate, false),
        }
    };
    // The alternate form shows the point of a whole number too.
    let digits = match digits.split_at(whole_digits(&digits)) {
        (whole, rest) if spec.alternate && f.is_finite() && !rest.starts_with('.') => {
            format!("{whole}.{rest}")
        }
        _ => digits,
    };
    let digits = group_float(&digits, spec.grouping);
    match spec.kind {
        Some('F' | 'E' | 'G') => digits.to_uppercase(),
        _ => digits,
    }
}

fn signed(negative: bool, sign: Option<char>) -> String {
    match (negative, sign) {
        (true, _) => "-".into(),
        (false, Some('+')) => "+".into(),
        (false, Some(' ')) => " ".into(),
        _ => String::new(),
    }
}

/// Rust's `1.5e3` as Python writes it: `1.5e+03`.
fn exponent(s: &str) -> String {
    let (mantissa, e) = s.split_once('e').unwrap_or((s, "0"));
    let e: i32 = e.parse().unwrap_or(0);
    format!("{mantissa}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
}

/// `%g`: `precision` significant digits, in fixed notation while the
/// exponent is small and with an exponent otherwise. `pointed` is the form
/// a precision with no type asks for: it turns to the exponent one digit
/// sooner, and a whole number keeps `.0`.
fn general(f: f64, precision: usize, alternate: bool, pointed: bool) -> String {
    // The exponent is that of the rounded number: 999.9 to three digits
    // is 1.00e3.
    let rounded = format!("{f:.*e}", precision - 1);
    let (mantissa, e) = rounded.split_once('e').unwrap_or((&rounded, "0"));
    let e: i32 = e.parse().unwrap_or(0);
    let digits = precision as i32;
    let trimmed = |s: &str| {
        if alternate {
            s.to_string()
        } else {
            trim_zeros(s)
        }
    };
    if e < -4 || e >= digits - i32::from(pointed) {
        exponent(&format!("{}e{e}", trimmed(mantissa)))
    } else {
        let s = trimmed(&format!("{f:.*}", (digits - 1 - e).max(0) as usize));
        if pointed && !s.contains('.') {
            format!("{s}.0")
        } else {
            s
        }
    }
}

fn trim_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

/// `digits` with `separator` between each `every` of them, counted from
/// the right.
fn group(digits: &str, separator: Option<char>, every: usize) -> String {
    let Some(separator) = separator else {
        return digits.to_string();
    };
    let mut out = String::new();
    for (n, c) in digits.chars().enumerate() {
        if n > 0 && (digits.len() - n).is_multiple_of(every) {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

/// How much of a float's digits is its whole part: what comes before the
/// point, the exponent or the percent sign.
fn whole_digits(digits: &str) -> usize {
    digits.find(['.', 'e', '%']).unwrap_or(digits.len())
}

/// A float's digits with those before the point grouped in threes.
fn group_float(s: &str, separator: Option<char>) -> String {
    if !s.starts_with(|c: char| c.is_ascii_digit()) {
        return s.to_string();
    }
    let (whole, rest) = s.split_at(whole_digits(s));
    format!("{}{rest}", group(whole, separator, 3))
}

/// The grouped digits `whole` with the zeros that fill the width put
/// before them and grouped with them: `00,001,234`, where zeros put
/// before the grouped digits would give `0001,234`. `others` is how many
/// more characters the field holds. A separator never comes first, so the
/// result can be one wider than asked.
fn zero_filled(whole: &str, others: usize, spec: &Spec, every: usize) -> String {
    let (Some(separator), '0', Some('=')) = (spec.grouping, spec.fill, spec.align) else {
        return whole.to_string();
    };
    let digits: String = whole.chars().filter(|c| *c != separator).collect();
    let mut count = digits.len().max(1);
    while count + (count - 1) / every + others < spec.width {
        count += 1;
    }
    let zeros = "0".repeat(count - digits.len().min(count));
    group(&format!("{zeros}{digits}"), Some(separator), every)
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
    let mut numbering = Numbering::Unset;
    Ok(Value::str(expand(i, template, a, &mut numbering, 2)?))
}

/// `template` with each replacement field filled from `a`. A field's
/// specification may hold fields of its own, and those may not: `nesting`
/// is how many levels are left.
fn expand(
    i: &mut Interpreter,
    template: &str,
    a: &Arguments,
    numbering: &mut Numbering,
    nesting: u8,
) -> Result<String, Exception> {
    if nesting == 0 {
        return Err(fail(i, ErrorKind::Value, "Max string recursion exceeded"));
    }
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        at += 1;
        if c != '{' && c != '}' {
            out.push(c);
            continue;
        }
        // A doubled brace is the brace itself.
        if chars.get(at) == Some(&c) {
            out.push(c);
            at += 1;
            continue;
        }
        if c == '}' || at == chars.len() {
            return Err(fail(
                i,
                ErrorKind::Value,
                format!("Single '{c}' encountered in format string"),
            ));
        }
        let (name, conversion, spec) = match field(&chars, &mut at) {
            Ok(field) => field,
            Err(message) => return Err(fail(i, ErrorKind::Value, message)),
        };
        let value = argument(i, &name, a, numbering)?;
        let value = match conversion {
            None => value,
            Some('r') => Value::str(py_repr(i, &value)?),
            Some('a') => Value::str(py_ascii(i, &value)?),
            Some('s') => Value::str(py_str(i, &value)?),
            Some(other) => {
                return Err(fail(
                    i,
                    ErrorKind::Value,
                    format!("Unknown conversion specifier {other}"),
                ));
            }
        };
        // A spec can hold nested fields: `{:{width}}`.
        let spec = if spec.contains('{') {
            expand(i, &spec, a, numbering, nesting - 1)?
        } else {
            spec
        };
        out.push_str(&format_value(i, &value, &spec)?);
    }
    Ok(out)
}

/// The replacement field that starts at `at`, just after its `{`: its
/// name, its conversion and its specification. `at` is left after the `}`
/// that closes it. What is wrong with the field is said in CPython's words.
fn field(chars: &[char], at: &mut usize) -> Result<(String, Option<char>, String), &'static str> {
    let start = *at;
    let mut ended = None;
    while ended.is_none() && *at < chars.len() {
        let c = chars[*at];
        *at += 1;
        match c {
            '{' => return Err("unexpected '{' in field name"),
            // A key is taken whole, whatever it holds.
            '[' => {
                while *at < chars.len() && chars[*at] != ']' {
                    *at += 1;
                }
            }
            '}' | ':' | '!' => ended = Some(c),
            _ => {}
        }
    }
    let Some(ended) = ended else {
        return Err("expected '}' before end of string");
    };
    let name: String = chars[start..*at - 1].iter().collect();
    let mut conversion = None;
    if ended == '}' {
        return Ok((name, conversion, String::new()));
    }
    if ended == '!' {
        let Some(&given) = chars.get(*at) else {
            return Err("end of string while looking for conversion specifier");
        };
        *at += 1;
        conversion = Some(given);
        if let Some(&next) = chars.get(*at) {
            *at += 1;
            if next == '}' {
                return Ok((name, conversion, String::new()));
            }
            if next != ':' {
                return Err("expected ':' after conversion specifier");
            }
        }
    }
    let start = *at;
    let mut depth = 1;
    while *at < chars.len() {
        let c = chars[*at];
        *at += 1;
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let spec = chars[start..*at - 1].iter().collect();
                    return Ok((name, conversion, spec));
                }
            }
            _ => {}
        }
    }
    Err("unmatched '{' in format spec")
}

/// What a field's name stands for: an argument, by its place, its number
/// or its keyword, and then what each `.name` and `[key]` after it reaches.
fn argument(i: &mut Interpreter, name: &str, a: &Arguments, numbering: &mut Numbering) -> Outcome {
    let split = name.find(['.', '[']).unwrap_or(name.len());
    let (head, mut rest) = name.split_at(split);
    let number = |digits: &str| {
        digits
            .parse::<usize>()
            .map_err(|_| "Too many decimal digits in format string")
    };
    let mut value = if head.bytes().all(|b| b.is_ascii_digit()) {
        let index = if head.is_empty() {
            numbering.next()
        } else {
            numbering.numbered().and_then(|()| number(head))
        };
        let index = index.map_err(|message| fail(i, ErrorKind::Value, message))?;
        match a.positional.get(index) {
            Some(value) => value.clone(),
            None => {
                return Err(fail(
                    i,
                    ErrorKind::Index,
                    format!("Replacement index {index} out of range for positional args tuple"),
                ));
            }
        }
    } else {
        match a.keyword(head) {
            Some(value) => value.clone(),
            None => return Err(raise(i, ExceptionClass::KeyError, vec![Value::str(head)])),
        }
    };
    while !rest.is_empty() {
        let (part, after) = if let Some(after) = rest.strip_prefix('.') {
            after.split_at(after.find(['.', '[']).unwrap_or(after.len()))
        } else if let Some(after) = rest.strip_prefix('[') {
            let Some(end) = after.find(']') else {
                return Err(fail(i, ErrorKind::Value, "Missing ']' in format string"));
            };
            (&after[..end], &after[end + 1..])
        } else {
            return Err(fail(
                i,
                ErrorKind::Value,
                "Only '.' or '[' may follow ']' in format field specifier",
            ));
        };
        if part.is_empty() {
            return Err(fail(
                i,
                ErrorKind::Value,
                "Empty attribute in format string",
            ));
        }
        value = if rest.starts_with('.') {
            i.member(&value, part)?
        } else if part.bytes().all(|b| b.is_ascii_digit()) {
            let index = number(part).map_err(|message| fail(i, ErrorKind::Value, message))?;
            i.index(&value, &Value::Int(index as i128))?
        } else {
            i.index(&value, &Value::str(part))?
        };
        rest = after;
    }
    Ok(value)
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
        "r" => Value::str(py_repr(i, &value)?),
        "a" => Value::str(py_ascii(i, &value)?),
        "s" => Value::str(py_str(i, &value)?),
        _ => value,
    };
    Ok(Value::str(format_value(i, &value, &spec)?))
}
