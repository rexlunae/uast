//! The methods of `bytes`, and encoding text to bytes.
//!
//! Most methods are those of `str` on the text with one character per byte
//! (Latin-1), whose results are turned back into bytes: what they do to
//! characters they do to bytes. Those that treat characters by Unicode's
//! classes (whitespace, case, line breaks) are written here, for bytes
//! know only ASCII's, and so are the searches (`find` and its kin), which
//! count in bytes and need no text made of them.

use crate::library::buffer_state::BufferState;
use crate::library::builtins::raise;
use crate::library::bytes_case;
use crate::library::encoding::Encoding;
use crate::library::error_mode::ErrorMode;
use crate::library::exception_class::ExceptionClass;
use crate::library::helpers::{Outcome, arg, fail, indexes, integer, method, opt, text};
use crate::library::str_methods;
use crate::library::sys_module::{class_name, index};
use std::ops::Range;
use std::rc::Rc;
use uast_eval::{Arguments, Class, ErrorKind, Exception, Interpreter, Value};

/// The bytes `b`, one character per byte.
pub(crate) fn latin1(b: &[u8]) -> String {
    b.iter().map(|&b| char::from(b)).collect()
}

/// The text `s` of characters below 256 as bytes, one per character.
fn from_latin1(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}

/// ASCII's whitespace, which is what bytes count as whitespace.
fn space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// A method of bytes, given them.
type Body = fn(&mut Interpreter, &[u8], Arguments) -> Outcome;

/// The method `name` of the bytes `b`, bound to them.
pub(crate) fn member(b: &Rc<[u8]>, name: &str) -> Option<Value> {
    let receiver = Value::Bytes(b.clone());
    let own: Option<Body> = match name {
        "decode" => Some(decode),
        "hex" => Some(crate::library::bytes_hex::hex),
        "find" => Some(|i, b, a| find(i, b, a, false, false)),
        "rfind" => Some(|i, b, a| find(i, b, a, true, false)),
        "index" => Some(|i, b, a| find(i, b, a, false, true)),
        "rindex" => Some(|i, b, a| find(i, b, a, true, true)),
        "count" => Some(count),
        "startswith" => Some(|i, b, a| affix(i, b, a, true)),
        "endswith" => Some(|i, b, a| affix(i, b, a, false)),
        "strip" => Some(|i, b, a| strip(i, b, a, true, true)),
        "lstrip" => Some(|i, b, a| strip(i, b, a, true, false)),
        "rstrip" => Some(|i, b, a| strip(i, b, a, false, true)),
        "lower" => Some(|_, b, _| Ok(Value::bytes(b.to_ascii_lowercase()))),
        "upper" => Some(|_, b, _| Ok(Value::bytes(b.to_ascii_uppercase()))),
        "isdigit" => Some(|_, b, _| every(b, |c| c.is_ascii_digit())),
        "isalpha" => Some(|_, b, _| every(b, |c| c.is_ascii_alphabetic())),
        "isalnum" => Some(|_, b, _| every(b, |c| c.is_ascii_alphanumeric())),
        "isspace" => Some(|_, b, _| every(b, space)),
        "isascii" => Some(|_, b, _| Ok(Value::Bool(b.is_ascii()))),
        "capitalize" => Some(|_, b, _| Ok(Value::bytes(bytes_case::capitalize(b)))),
        "title" => Some(|_, b, _| Ok(Value::bytes(bytes_case::title(b)))),
        "swapcase" => Some(|_, b, _| Ok(Value::bytes(bytes_case::swapcase(b)))),
        "islower" => Some(|_, b, _| Ok(Value::Bool(bytes_case::is_lower(b)))),
        "isupper" => Some(|_, b, _| Ok(Value::Bool(bytes_case::is_upper(b)))),
        "istitle" => Some(|_, b, _| Ok(Value::Bool(bytes_case::is_title(b)))),
        "splitlines" => Some(splitlines),
        "translate" => Some(translate),
        "maketrans" => Some(|i, _, a| maketrans(i, a)),
        "__contains__" => Some(holds),
        "split" | "rsplit" => {
            // Split on runs of whitespace when no separator is given.
            let reverse = name == "rsplit";
            return Some(method(name, &receiver, move |i, r, a| {
                let Value::Bytes(b) = r else { unreachable!() };
                match a.get(0, "sep") {
                    None | Some(Value::None) => {
                        let mut parts: Vec<Value> = b
                            .split(|c| space(*c))
                            .filter(|p| !p.is_empty())
                            .map(Value::bytes)
                            .collect();
                        // A negative limit is none, as in Python.
                        let limit = match opt(&a, 1, "maxsplit") {
                            Some(n) => integer(i, &n)?,
                            None => -1,
                        };
                        if limit >= 0 && (limit as usize) < parts.len() {
                            parts = rejoin(b, parts, limit as usize, reverse);
                        }
                        Ok(Value::list(parts))
                    }
                    Some(_) => through(i, b, if reverse { "rsplit" } else { "split" }, a),
                }
            }));
        }
        "join" | "replace" | "partition" | "rpartition" | "removeprefix" | "removesuffix"
        | "center" | "ljust" | "rjust" | "zfill" | "expandtabs" => None,
        _ => return None,
    };
    let name: Rc<str> = name.into();
    Some(match own {
        Some(body) => method(&name, &receiver, move |i, r, a| {
            let Value::Bytes(b) = r else { unreachable!() };
            body(i, b, a)
        }),
        None => {
            let called = name.clone();
            method(&name, &receiver, move |i, r, a| {
                let Value::Bytes(b) = r else { unreachable!() };
                through(i, b, &called, a)
            })
        }
    })
}

/// `parts` (split on whitespace) with those after the first `n` splits, or
/// before the last `n` for `reverse`, joined back as `bytes` has them.
fn rejoin(b: &[u8], parts: Vec<Value>, n: usize, reverse: bool) -> Vec<Value> {
    // The rest is taken from the bytes themselves, so its own whitespace
    // stays as it was, without the whitespace at its outer end.
    let words: Vec<&[u8]> = b.split(|c| space(*c)).filter(|p| !p.is_empty()).collect();
    let offset = |w: &[u8]| w.as_ptr() as usize - b.as_ptr() as usize;
    if reverse {
        let keep = words.len() - n;
        let last = words[keep - 1];
        let rest = &b[..offset(last) + last.len()];
        let start = rest.iter().position(|c| !space(*c)).unwrap_or(0);
        let mut out = vec![Value::bytes(&rest[start..])];
        out.extend(parts.into_iter().skip(keep));
        out
    } else {
        let first = words[n];
        let rest = &b[offset(first)..];
        let end = rest.iter().rposition(|c| !space(*c)).map_or(0, |e| e + 1);
        let mut out: Vec<Value> = parts.into_iter().take(n).collect();
        out.push(Value::bytes(&rest[..end]));
        out
    }
}

fn every(b: &[u8], test: fn(u8) -> bool) -> Outcome {
    Ok(Value::Bool(!b.is_empty() && b.iter().all(|c| test(*c))))
}

/// The library's buffer of bytes that `class` is or derives from, a
/// `bytearray`, a `memoryview` or an `array`: the class that knows which
/// bytes its objects hold.
fn buffer_class(class: &Rc<Class>) -> Option<Rc<Class>> {
    let module = class.members.borrow().get_str("__module__");
    let library = match (&*class.name, module) {
        ("bytearray", Some(Value::Str(module))) => &*module == "_bytearray",
        ("memoryview", Some(Value::Str(module))) => &*module == "_memoryview",
        ("array", Some(Value::Str(module))) => &*module == "array",
        _ => false,
    };
    match library {
        true => Some(class.clone()),
        false => class.bases.iter().find_map(buffer_class),
    }
}

/// Whether `value` is one of the library's buffers of bytes, whose bytes
/// may be others the next time they are read.
pub(crate) fn is_buffer(value: &Value) -> bool {
    matches!(value, Value::Object(o) if buffer_class(&o.class).is_some())
}

/// Which state the bytes the buffer `value` holds are in, where that is
/// kept: the stamp of a bytearray or an array ([`BufferState`]), and for
/// a view that of what it is a view of. Bytes never change, and are in
/// state 0, which no buffer that can change is in. While the stamp
/// stands the buffer holds what it held. `None` for what has to be read
/// to be known: a view that was released, a buffer its class never set
/// up.
pub(crate) fn buffer_stamp(value: &Value) -> Option<u64> {
    let Value::Object(object) = value else {
        return None;
    };
    let class = buffer_class(&object.class)?;
    match &*class.name {
        "bytearray" | "array" => BufferState::stamp(object),
        "memoryview" => {
            let fields = object.fields.borrow();
            match (fields.get_str("_released"), fields.get_str("_object")) {
                (Some(Value::Bool(false)), Some(Value::Bytes(_))) => Some(0),
                (Some(Value::Bool(false)), Some(viewed)) if is_bytearray(&viewed) => {
                    buffer_stamp(&viewed)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether `value` is a bytearray, or of a class deriving from it.
pub(crate) fn is_bytearray(value: &Value) -> bool {
    matches!(value, Value::Object(o) if buffer_class(&o.class).is_some_and(|c| *c.name == *crate::library::builtin_type::BuiltinType::Bytearray.name()))
}

/// The bytes the buffer `value` holds, read as one run of them; `None`
/// for what is no buffer of the library's. They are what the library's
/// class says they are, whatever a class deriving from it says of
/// itself (`__bytes__`): a buffer is read, not asked.
///
/// A view that steps over bytes holds no one run of them, and raises
/// `BufferError` as CPython's does (`_read` in `memoryview.py`).
pub(crate) fn buffer_bytes(
    i: &mut Interpreter,
    value: &Value,
) -> Result<Option<Rc<[u8]>>, Exception> {
    held(i, value, "_read")
}

/// The bytes the buffer `value` holds, gathered however they lie in
/// what it is a view of: what `bytes(value)` gives. `None` for what is
/// no buffer of the library's.
pub(crate) fn buffer_gathered(
    i: &mut Interpreter,
    value: &Value,
) -> Result<Option<Rc<[u8]>>, Exception> {
    held(i, value, "__bytes__")
}

/// The bytes the library's buffer `value` holds, as its class's
/// `reader` gives them, or its `__bytes__` where it has no such member.
fn held(i: &mut Interpreter, value: &Value, reader: &str) -> Result<Option<Rc<[u8]>>, Exception> {
    let Value::Object(object) = value else {
        return Ok(None);
    };
    let read = buffer_class(&object.class).and_then(|library| {
        let members = library.members.borrow();
        members
            .get_str(reader)
            .or_else(|| members.get_str("__bytes__"))
    });
    let Some(read) = read else {
        return Ok(None);
    };
    match i.call(&read, Arguments::new(vec![value.clone()]))? {
        Value::Bytes(bytes) => Ok(Some(bytes)),
        other => Err(fail(
            i,
            ErrorKind::Type,
            format!("a buffer's bytes are no bytes ({})", other.kind_name()),
        )),
    }
}

/// The bytes a bytes-like value holds, read as one run: bytes
/// themselves, those an object of a class deriving from `bytes` keeps,
/// or what a buffer of the library's (a bytearray, a memoryview, an
/// array) holds now. `None` for anything else, an object that only says
/// which bytes it is (`__bytes__`) among them.
pub(crate) fn bytes_like(i: &mut Interpreter, v: &Value) -> Result<Option<Rc<[u8]>>, Exception> {
    match v {
        Value::Bytes(b) => Ok(Some(b.clone())),
        Value::Object(_) => match buffer_bytes(i, v)? {
            Some(held) => Ok(Some(held)),
            None => Ok(match i.host().unwrap(v) {
                Some(Value::Bytes(b)) => Some(b),
                _ => None,
            }),
        },
        _ => Ok(None),
    }
}

/// The bytes of `v` where a bytes-like object is required.
pub(crate) fn bytes_required(i: &mut Interpreter, v: &Value) -> Result<Rc<[u8]>, Exception> {
    match bytes_like(i, v)? {
        Some(bytes) => Ok(bytes),
        None => {
            let class = class_name(i, v);
            Err(fail(
                i,
                ErrorKind::Type,
                format!("a bytes-like object is required, not '{class}'"),
            ))
        }
    }
}

/// The bytes `v` is made into by `bytes(v)`: bytes themselves, or what
/// an object says it is (`__bytes__`).
pub(crate) fn bytes_of(i: &mut Interpreter, v: &Value) -> Result<Rc<[u8]>, Exception> {
    match v {
        Value::Bytes(b) => Ok(b.clone()),
        // A bytearray, or any object that says which bytes it is.
        Value::Object(o) if o.class.member("__bytes__").is_some() => {
            let to_bytes = i.member(v, "__bytes__")?;
            match i.call(&to_bytes, Arguments::default())? {
                Value::Bytes(b) => Ok(b),
                other => Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("__bytes__ returned non-bytes (type {})", other.kind_name()),
                )),
            }
        }
        other => Err(fail(
            i,
            ErrorKind::Type,
            format!(
                "a bytes-like object is required, not '{}'",
                other.kind_name()
            ),
        )),
    }
}

fn strip(i: &mut Interpreter, b: &[u8], a: Arguments, left: bool, right: bool) -> Outcome {
    let chars: Option<Rc<[u8]>> = match a.get(0, "chars") {
        None | Some(Value::None) => None,
        Some(v) => Some(bytes_required(i, &v.clone())?),
    };
    let strips = |c: &u8| match &chars {
        Some(set) => set.contains(c),
        None => space(*c),
    };
    let start = if left {
        b.iter().position(|c| !strips(c)).unwrap_or(b.len())
    } else {
        0
    };
    let end = if right {
        b.iter().rposition(|c| !strips(c)).map_or(0, |e| e + 1)
    } else {
        b.len()
    };
    Ok(Value::bytes(if start < end { &b[start..end] } else { &[] }))
}

fn splitlines(i: &mut Interpreter, b: &[u8], a: Arguments) -> Outcome {
    let keep = match opt(&a, 0, "keepends") {
        Some(v) => i.truth(&v)?,
        None => false,
    };
    let mut out = vec![];
    let mut start = 0;
    let mut at = 0;
    while at < b.len() {
        let ending = match b[at] {
            b'\r' if b.get(at + 1) == Some(&b'\n') => 2,
            b'\r' | b'\n' => 1,
            _ => 0,
        };
        if ending == 0 {
            at += 1;
            continue;
        }
        let end = if keep { at + ending } else { at };
        out.push(Value::bytes(&b[start..end]));
        at += ending;
        start = at;
    }
    if start < b.len() {
        out.push(Value::bytes(&b[start..]));
    }
    Ok(Value::list(out))
}

/// `startswith` and `endswith`: whether the bytes, or those of them
/// between the bounds given, start or end with what is given, or with
/// one of a tuple of them. Each of a tuple is tried as it is reached:
/// what comes after one that matches is not looked at, so it is not
/// refused.
fn affix(i: &mut Interpreter, b: &[u8], a: Arguments, prefix: bool) -> Outcome {
    let name = if prefix { "startswith" } else { "endswith" };
    let (wanted, bounds) = str_methods::affix_arguments(i, "bytes", name, &a)?;
    let within = str_methods::affix_places(bounds, b.len()).map(|places| &b[places]);
    let candidates = match &wanted {
        Value::Tuple(t) => t.to_vec(),
        other => vec![other.clone()],
    };
    for candidate in candidates {
        let affix = match &wanted {
            Value::Tuple(_) => bytes_required(i, &candidate)?,
            _ => match bytes_like(i, &candidate)? {
                Some(affix) => affix,
                None => {
                    let class = class_name(i, &candidate);
                    let message =
                        format!("{name} first arg must be bytes or a tuple of bytes, not {class}");
                    return Err(fail(i, ErrorKind::Type, message));
                }
            },
        };
        if within.is_some_and(|within| {
            if prefix {
                within.starts_with(&affix)
            } else {
                within.ends_with(&affix)
            }
        }) {
            return Ok(Value::Bool(true));
        }
    }
    Ok(Value::Bool(false))
}

/// What a search of bytes looks for, and which of the bytes it looks in.
type Sought = (Rc<[u8]>, Option<Range<usize>>);

/// What `find`, `count` or one of their kin (`name`) is given, as CPython
/// takes it: the bounds first, then what to look for; and which of the
/// bytes `length` long it looks in, none when the bounds leave none.
fn sought(
    i: &mut Interpreter,
    length: usize,
    name: &str,
    a: &Arguments,
) -> Result<Sought, Exception> {
    let (wanted, bounds) = str_methods::affix_arguments(i, "bytes", name, a)?;
    let needle = needle(i, &wanted)?;
    Ok((needle, str_methods::affix_places(bounds, length)))
}

/// What a search of bytes looks for: a buffer's bytes, or one byte given
/// as a whole number (an int, a bool, or what is one as an index is).
fn needle(i: &mut Interpreter, v: &Value) -> Result<Rc<[u8]>, Exception> {
    if let Some(bytes) = bytes_like(i, v)? {
        return Ok(bytes);
    }
    if !indexes(i, v) {
        let class = class_name(i, v);
        return Err(fail(
            i,
            ErrorKind::Type,
            format!("argument should be integer or bytes-like object, not '{class}'"),
        ));
    }
    match u8::try_from(index(i, v)?) {
        Ok(byte) => Ok(Rc::from([byte].as_slice())),
        Err(_) => Err(fail(i, ErrorKind::Value, "byte must be in range(0, 256)")),
    }
}

/// `find`, `rfind`, `index` and `rindex`: where the first (or, from the
/// right, the last) of what is sought starts, counted in bytes, so the
/// bytes are searched as they are, without being made text. What is not
/// there is -1, or an error where the method `raises`.
fn find(i: &mut Interpreter, b: &[u8], a: Arguments, from_right: bool, raises: bool) -> Outcome {
    let name = match (from_right, raises) {
        (false, false) => "find",
        (true, false) => "rfind",
        (false, true) => "index",
        (true, true) => "rindex",
    };
    let (needle, places) = sought(i, b.len(), name, &a)?;
    let found = places.and_then(|places| {
        let within = &b[places.clone()];
        let at = if from_right {
            memchr::memmem::rfind(within, &needle)
        } else {
            memchr::memmem::find(within, &needle)
        };
        at.map(|at| places.start + at)
    });
    match found {
        Some(at) => Ok(Value::Int(at as i128)),
        None if raises => Err(fail(i, ErrorKind::Value, "subsection not found")),
        None => Ok(Value::Int(-1)),
    }
}

/// `count`: how many times what is sought is in the bytes, none of them
/// overlapping; nothing is between each two bytes and at both ends.
fn count(i: &mut Interpreter, b: &[u8], a: Arguments) -> Outcome {
    let (needle, places) = sought(i, b.len(), "count", &a)?;
    let Some(places) = places else {
        return Ok(Value::Int(0));
    };
    let within = &b[places];
    Ok(Value::Int(if needle.is_empty() {
        within.len() as i128 + 1
    } else {
        memchr::memmem::find_iter(within, &needle).count() as i128
    }))
}

/// `str`'s method `name` on the bytes as text, with bytes arguments as text
/// and text results as bytes.
fn through(i: &mut Interpreter, b: &[u8], name: &str, a: Arguments) -> Outcome {
    let text: Rc<str> = latin1(b).into();
    let Some(found) = str_methods::member(&text, name) else {
        return Err(fail(
            i,
            ErrorKind::Attribute,
            format!("a bytes has no member {name}"),
        ));
    };
    // `join` takes an iterable of bytes-like objects.
    let positional = if name == "join" {
        vec![Value::list(joined(i, &a)?)]
    } else {
        let mut out = vec![];
        for (at, v) in a.positional.iter().enumerate() {
            out.push(as_text(i, name, at, v)?);
        }
        out
    };
    let mut keywords = vec![];
    for (k, v) in &a.keywords {
        // The one argument that is bytes and has a name is what to
        // split at.
        let at = if &**k == "sep" { 0 } else { usize::MAX };
        keywords.push((k.clone(), as_text(i, name, at, v)?));
    }
    let result = i.call(
        &found,
        Arguments {
            positional,
            keywords,
        },
    )?;
    let result = to_bytes(&result);
    // What the bytes were parted at is given back as it was given, a
    // bytearray as the bytearray it is.
    if let ("partition" | "rpartition", Value::Tuple(parts), Some(given)) =
        (name, &result, a.positional.first())
        && let [before, Value::Bytes(at), after] = &parts[..]
        && !at.is_empty()
    {
        return Ok(Value::tuple(vec![
            before.clone(),
            given.clone(),
            after.clone(),
        ]));
    }
    Ok(result)
}

/// The parts `join` is given, as text: each is bytes-like, and one that
/// cannot be read as bytes, for whatever reason, is refused as none.
fn joined(i: &mut Interpreter, a: &Arguments) -> Result<Vec<Value>, Exception> {
    let parts = arg(i, a, 0, "iterable")?;
    let parts = match i.elements(&parts) {
        Ok(parts) => parts,
        Err(e) if e.kind == Some(ErrorKind::Type) => {
            return Err(fail(i, ErrorKind::Type, "can only join an iterable"));
        }
        Err(e) => return Err(e),
    };
    let mut texts = Vec::with_capacity(parts.len());
    for (n, part) in parts.iter().enumerate() {
        match bytes_like(i, part) {
            Ok(Some(bytes)) => texts.push(Value::str(latin1(&bytes))),
            _ => {
                let class = class_name(i, part);
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("sequence item {n}: expected a bytes-like object, {class} found"),
                ));
            }
        }
    }
    Ok(texts)
}

/// The argument `v` at `at` of `str`'s method `name`, as that method
/// takes it: what is bytes-like where bytes are taken as text, and
/// anything else (a count, a place) as it is. Text is refused where
/// bytes are taken, as is an object that only says which bytes it is.
fn as_text(i: &mut Interpreter, name: &str, at: usize, v: &Value) -> Result<Value, Exception> {
    let text = |bytes: &[u8]| Value::str(latin1(bytes));
    match (name, at) {
        // What pads is one byte, of bytes or of a bytearray: no other
        // buffer is taken.
        ("center" | "ljust" | "rjust", 1) => {
            let fill = match v {
                Value::Object(_) if !is_bytearray(v) && i.host().unwrap(v).is_none() => None,
                _ => bytes_like(i, v)?,
            };
            match fill {
                Some(fill) if fill.len() == 1 => Ok(text(&fill)),
                _ => {
                    let class = match v {
                        Value::None => "None".to_string(),
                        other => class_name(i, other),
                    };
                    Err(fail(
                        i,
                        ErrorKind::Type,
                        format!(
                            "{name}() argument 2 must be a byte string of length 1, not {class}"
                        ),
                    ))
                }
            }
        }
        ("replace", 0 | 1)
        | ("split" | "rsplit" | "partition" | "rpartition" | "removeprefix" | "removesuffix", 0) => {
            Ok(text(&bytes_required(i, v)?))
        }
        _ => Ok(v.clone()),
    }
}

/// `element in b`, asked of the bytes themselves (`b.__contains__`),
/// which the evaluator does for an element that is neither bytes nor a
/// byte's value: any bytes-like object is looked for as bytes are, and
/// a whole number is a byte's value or an error.
fn holds(i: &mut Interpreter, b: &[u8], a: Arguments) -> Outcome {
    let element = arg(i, &a, 0, "key")?;
    // A whole number, as an index is one, is a byte's value. One that
    // cannot say which number it is is looked for as a buffer instead,
    // and refused as none.
    if indexes(i, &element)
        && let Ok(byte) = index(i, &element)
    {
        return match u8::try_from(byte) {
            Ok(byte) => Ok(Value::Bool(b.contains(&byte))),
            Err(_) => Err(fail(i, ErrorKind::Value, "byte must be in range(0, 256)")),
        };
    }
    let part = bytes_required(i, &element)?;
    Ok(Value::Bool(
        part.is_empty() || b.windows(part.len()).any(|run| run == &*part),
    ))
}

/// A result of `str`'s method as `bytes` gives it.
fn to_bytes(v: &Value) -> Value {
    match v {
        Value::Str(s) => Value::bytes(from_latin1(s)),
        Value::List(l) => Value::list(l.borrow().iter().map(to_bytes).collect()),
        Value::Tuple(t) => Value::tuple(t.iter().map(to_bytes).collect()),
        other => other.clone(),
    }
}

fn encoding(i: &mut Interpreter, a: &Arguments) -> Result<Encoding, Exception> {
    match opt(a, 0, "encoding") {
        Some(v) => {
            let name = text(i, &v)?;
            encoding_named(i, &name)
        }
        None => Ok(Encoding::Utf8),
    }
}

/// The encoding `name`, or Python's `LookupError` for one it does not know.
pub(crate) fn encoding_named(i: &mut Interpreter, name: &str) -> Result<Encoding, Exception> {
    Encoding::from_name(name).ok_or_else(|| {
        raise(
            i,
            ExceptionClass::LookupError,
            vec![Value::str(format!("unknown encoding: {name}"))],
        )
    })
}

/// An `errors=` handler: one of those known, or the name of another, which
/// is looked up (and refused) only when an error needs it, as Python does.
pub(crate) type Handler = Result<ErrorMode, Rc<str>>;

pub(crate) fn handler_named(name: &str) -> Handler {
    ErrorMode::from_name(name).ok_or_else(|| name.into())
}

fn errors(i: &mut Interpreter, a: &Arguments) -> Result<Handler, Exception> {
    Ok(match opt(a, 1, "errors") {
        Some(v) => handler_named(&text(i, &v)?),
        None => Ok(ErrorMode::Strict),
    })
}

/// The handler, now that an error needs it.
fn on_error(i: &mut Interpreter, handler: &Handler) -> Result<ErrorMode, Exception> {
    handler.clone().map_err(|name| {
        raise(
            i,
            ExceptionClass::LookupError,
            vec![Value::str(format!("unknown error handler name '{name}'"))],
        )
    })
}

/// A Unicode error of `class` made as CPython makes one: the codec, the
/// text or bytes, where what it could not take starts and ends, and why.
pub(crate) fn unicode_error(
    i: &mut Interpreter,
    class: ExceptionClass,
    codec: &str,
    object: Value,
    (start, end): (usize, usize),
    reason: &str,
) -> Exception {
    let position = |at: usize| Value::Int(at as i128);
    raise(
        i,
        class,
        vec![
            Value::str(codec),
            object,
            position(start),
            position(end),
            Value::str(reason),
        ],
    )
}

/// `str.encode(encoding="utf-8", errors="strict")`.
pub(crate) fn encode(i: &mut Interpreter, s: &str, a: Arguments) -> Outcome {
    let encoding = encoding(i, &a)?;
    let errors = errors(i, &a)?;
    Ok(Value::bytes(encode_with(i, s, encoding, &errors)?))
}

/// `s` encoded as `encoding`, with `errors` handling what it cannot hold.
pub(crate) fn encode_with(
    i: &mut Interpreter,
    s: &str,
    encoding: Encoding,
    errors: &Handler,
) -> Result<Vec<u8>, Exception> {
    // The byte each character is, where it has one.
    let byte: fn(char) -> Option<u8> = match encoding {
        Encoding::Utf8 => return Ok(s.as_bytes().to_vec()),
        Encoding::Utf8Sig => {
            let mut out = b"\xef\xbb\xbf".to_vec();
            out.extend(s.as_bytes());
            return Ok(out);
        }
        wide if wide.is_wide() => return Ok(crate::library::encoding::wide_encode(s, wide)),
        Encoding::UnicodeEscape => {
            return Ok(crate::library::encoding::unicode_escape(s));
        }
        Encoding::Ascii => |c| u8::try_from(c as u32).ok().filter(u8::is_ascii),
        Encoding::Latin1 => |c| u8::try_from(c as u32).ok(),
        Encoding::Cp1252 => crate::library::encoding::cp1252_byte,
        _ => unreachable!("the Unicode encodings are encoded above"),
    };
    let mut out = Vec::with_capacity(s.len());
    for (at, c) in s.chars().enumerate() {
        match byte(c) {
            Some(b) => out.push(b),
            None => match on_error(i, errors)? {
                ErrorMode::Ignore => {}
                ErrorMode::Replace => out.push(b'?'),
                ErrorMode::BackslashReplace => {
                    out.extend(crate::library::encoding::escaped(c).bytes());
                }
                ErrorMode::XmlCharRefReplace => {
                    out.extend(format!("&#{};", c as u32).bytes());
                }
                ErrorMode::Strict => {
                    // CPython names the run of characters the encoding
                    // cannot hold, from this one to the next it can.
                    let end = s
                        .chars()
                        .skip(at + 1)
                        .position(|c| byte(c).is_some())
                        .map_or(s.chars().count(), |n| at + 1 + n);
                    let (codec, reason) = match encoding {
                        Encoding::Ascii => ("ascii", "ordinal not in range(128)"),
                        Encoding::Latin1 => ("latin-1", "ordinal not in range(256)"),
                        _ => ("charmap", "character maps to <undefined>"),
                    };
                    return Err(unicode_error(
                        i,
                        ExceptionClass::UnicodeEncodeError,
                        codec,
                        Value::str(s),
                        (at, end),
                        reason,
                    ));
                }
            },
        }
    }
    Ok(out)
}

/// `b` decoded as UTF-8: each invalid sequence left out (`Ignore`) or made
/// U+FFFD (`Replace`), or `Err` with the position of the first and how
/// many bytes it is, `None` for a character the end cuts off (`Strict`,
/// and a handler not known).
fn utf8(b: &[u8], errors: &Handler) -> Result<String, (usize, Option<usize>)> {
    let mut out = String::with_capacity(b.len());
    let mut rest = b;
    loop {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                out.push_str(valid);
                return Ok(out);
            }
            Err(e) => {
                let (valid, after) = rest.split_at(e.valid_up_to());
                // The prefix is valid UTF-8, as the error says.
                out.push_str(std::str::from_utf8(valid).unwrap_or_default());
                // An incomplete sequence at the end is the rest of the input.
                let skip = e.error_len().unwrap_or(after.len());
                match errors {
                    Ok(ErrorMode::Replace) => out.push('\u{fffd}'),
                    Ok(ErrorMode::Ignore) => {}
                    Ok(ErrorMode::BackslashReplace) => {
                        for byte in &after[..skip] {
                            out.push_str(&format!("\\x{byte:02x}"));
                        }
                    }
                    Ok(ErrorMode::Strict | ErrorMode::XmlCharRefReplace) | Err(_) => {
                        return Err((b.len() - rest.len() + e.valid_up_to(), e.error_len()));
                    }
                }
                rest = &after[skip..];
            }
        }
    }
}

/// `bytes.decode(encoding="utf-8", errors="strict")`.
pub(crate) fn decode(i: &mut Interpreter, b: &[u8], a: Arguments) -> Outcome {
    let encoding = encoding(i, &a)?;
    let errors = errors(i, &a)?;
    Ok(Value::str(decode_with(i, b, encoding, &errors)?))
}

/// `b` decoded as `encoding`, with `errors` handling what is not valid.
pub(crate) fn decode_with(
    i: &mut Interpreter,
    b: &[u8],
    encoding: Encoding,
    errors: &Handler,
) -> Result<String, Exception> {
    let (b, encoding) = match encoding {
        Encoding::Utf8Sig => (b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b), Encoding::Utf8),
        other => (b, other),
    };
    Ok(match encoding {
        Encoding::Latin1 => latin1(b),
        wide @ (Encoding::Utf16
        | Encoding::Utf16Le
        | Encoding::Utf16Be
        | Encoding::Utf16BeMarked
        | Encoding::Utf32
        | Encoding::Utf32Le
        | Encoding::Utf32Be
        | Encoding::Utf32BeMarked) => {
            let (codec, read) = crate::library::encoding::wide_decode(b, wide);
            let mut out = String::with_capacity(read.len());
            for c in read {
                match c {
                    Ok(c) => out.push(c),
                    Err(e) => match on_error(i, errors)? {
                        ErrorMode::Ignore => {}
                        ErrorMode::Replace => out.push('\u{fffd}'),
                        ErrorMode::BackslashReplace => {
                            for byte in &b[e.start..e.end] {
                                out.push_str(&format!("\\x{byte:02x}"));
                            }
                        }
                        ErrorMode::Strict | ErrorMode::XmlCharRefReplace => {
                            return Err(unicode_error(
                                i,
                                ExceptionClass::UnicodeDecodeError,
                                codec,
                                Value::bytes(b),
                                (e.start, e.end),
                                e.reason,
                            ));
                        }
                    },
                }
            }
            out
        }
        Encoding::Cp1252 => {
            let mut out = String::with_capacity(b.len());
            for (at, &c) in b.iter().enumerate() {
                match crate::library::encoding::cp1252_char(c) {
                    Some(c) => out.push(c),
                    None => match on_error(i, errors)? {
                        ErrorMode::Ignore => {}
                        ErrorMode::Replace => out.push('\u{fffd}'),
                        ErrorMode::BackslashReplace => out.push_str(&format!("\\x{c:02x}")),
                        ErrorMode::Strict | ErrorMode::XmlCharRefReplace => {
                            return Err(unicode_error(
                                i,
                                ExceptionClass::UnicodeDecodeError,
                                "charmap",
                                Value::bytes(b),
                                (at, at + 1),
                                "character maps to <undefined>",
                            ));
                        }
                    },
                }
            }
            out
        }
        Encoding::UnicodeEscape => match crate::library::encoding::unicode_unescape(b) {
            Ok(s) => s,
            Err(message) => {
                return Err(raise(
                    i,
                    ExceptionClass::UnicodeDecodeError,
                    vec![Value::str(format!(
                        "'unicodeescape' codec can't decode bytes: {message}"
                    ))],
                ));
            }
        },
        Encoding::Utf8 | Encoding::Utf8Sig => match utf8(b, errors) {
            Ok(s) => s,
            Err((at, length)) => {
                on_error(i, errors)?;
                let (end, reason) = crate::library::file_methods::undecodable_run(b, at, length);
                return Err(unicode_error(
                    i,
                    ExceptionClass::UnicodeDecodeError,
                    "utf-8",
                    Value::bytes(b),
                    (at, end),
                    reason,
                ));
            }
        },
        Encoding::Ascii => {
            let mut out = String::with_capacity(b.len());
            for (at, &c) in b.iter().enumerate() {
                if c.is_ascii() {
                    out.push(char::from(c));
                } else {
                    match on_error(i, errors)? {
                        ErrorMode::Ignore => {}
                        ErrorMode::Replace => out.push('\u{fffd}'),
                        ErrorMode::BackslashReplace => out.push_str(&format!("\\x{c:02x}")),
                        ErrorMode::Strict | ErrorMode::XmlCharRefReplace => {
                            return Err(unicode_error(
                                i,
                                ExceptionClass::UnicodeDecodeError,
                                "ascii",
                                Value::bytes(b),
                                (at, at + 1),
                                "ordinal not in range(128)",
                            ));
                        }
                    }
                }
            }
            out
        }
    })
}

/// Whether the constructor was given `name` (the argument at `at`), which
/// is a string wherever it is given: `None` does not stand for leaving it
/// out.
fn named(i: &mut Interpreter, a: &Arguments, at: usize, name: &str) -> Result<bool, Exception> {
    let Some(v) = a.get(at, name).cloned() else {
        return Ok(false);
    };
    if string(i, &v).is_some() {
        return Ok(true);
    }
    let kind = crate::library::builtins::type_of(i, &v);
    let kind = match i.member(&kind, "__name__") {
        // As CPython's argument errors name it.
        _ if matches!(v, Value::None) => "None".to_string(),
        Ok(Value::Str(kind)) => kind.to_string(),
        _ => v.kind_name().to_string(),
    };
    Err(fail(
        i,
        ErrorKind::Type,
        format!("bytes() argument '{name}' must be str, not {kind}"),
    ))
}

/// The text `v` is, when it is a string or of a class deriving from `str`.
fn string(i: &mut Interpreter, v: &Value) -> Option<Rc<str>> {
    match v {
        Value::Str(s) => Some(s.clone()),
        Value::Object(_) => match i.host().unwrap(v) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        },
        _ => None,
    }
}

/// `bytes(source, encoding, errors)`: empty, zeros, what an object's
/// `__bytes__` gives, the integers of an iterable, or text encoded.
/// `encoding` and `errors` go with text only, and text only with an
/// encoding.
pub(crate) fn construct(i: &mut Interpreter, a: Arguments) -> Outcome {
    let encoding = named(i, &a, 1, "encoding")?;
    let errors = named(i, &a, 2, "errors")?;
    let source = a.get(0, "source").cloned();
    let text = source.as_ref().and_then(|v| string(i, v));
    if encoding {
        let Some(text) = text else {
            return Err(fail(
                i,
                ErrorKind::Type,
                "encoding without a string argument",
            ));
        };
        let rest = Arguments {
            positional: a.positional.iter().skip(1).cloned().collect(),
            keywords: a.keywords.clone(),
        };
        return encode(i, &text, rest);
    }
    if errors {
        let message = match text {
            Some(_) => "string argument without an encoding",
            None => "errors without a string argument",
        };
        return Err(fail(i, ErrorKind::Type, message));
    }
    let Some(source) = source else {
        return Ok(Value::bytes([]));
    };
    match source {
        Value::Bytes(_) => Ok(source),
        // An object that says which bytes it is, before its items are
        // asked for: an array of wider numbers is not a byte for each.
        Value::Object(ref o) if o.class.member("__bytes__").is_some() => {
            Ok(Value::Bytes(bytes_of(i, &source)?))
        }
        _ if text.is_some() => Err(fail(
            i,
            ErrorKind::Type,
            "string argument without an encoding",
        )),
        other => match whole(i, &other)? {
            // As many zeros as a whole number says.
            Some(count) => match usize::try_from(count) {
                Ok(count) => Ok(Value::bytes(vec![0; count])),
                Err(_) => Err(fail(i, ErrorKind::Value, "negative count")),
            },
            None => Ok(Value::Bytes(values(i, &other)?)),
        },
    }
}

/// The whole number `v` is, where one says how many bytes to make: an
/// int, a bool, or what an object's `__index__` gives. `None` for what
/// is no whole number.
fn whole(i: &mut Interpreter, v: &Value) -> Result<Option<i128>, Exception> {
    if !indexes(i, v) {
        return Ok(None);
    }
    match index(i, v) {
        Ok(count) => Ok(Some(count)),
        // What cannot say which number it is is made of its values, if
        // it has any, and refused as what has none.
        Err(e) if crate::library::helpers::is_type_error(i, &e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The bytes `bytes(v)` makes of what is neither bytes, text nor a
/// count: those a bytes-like object holds, or the values an iterable
/// gives, each a whole number that is a byte's. What cannot be iterated
/// cannot be made into bytes.
fn values(i: &mut Interpreter, v: &Value) -> Result<Rc<[u8]>, Exception> {
    if let Some(held) = bytes_like(i, v)? {
        return Ok(held);
    }
    // A list of plain numbers that are each a byte's is read at once:
    // reading a plain number runs nothing that could change the list.
    if let Value::List(list) = v {
        let plain = |element: &Value| match element {
            Value::Int(n) => u8::try_from(*n).ok(),
            _ => None,
        };
        let bytes: Option<Vec<u8>> = list.borrow().iter().map(plain).collect();
        if let Some(bytes) = bytes {
            return Ok(bytes.into());
        }
    }
    let class = class_name(i, v);
    let mut steps = match i.steps(v) {
        Ok(steps) => steps,
        // That it gives no elements at all, not an error one of them
        // raised as it was made.
        Err(e)
            if e.kind == Some(ErrorKind::Type)
                && e.message == format!("'{class}' object is not iterable") =>
        {
            return Err(fail(
                i,
                ErrorKind::Type,
                format!("cannot convert '{class}' object to bytes"),
            ));
        }
        Err(e) => return Err(e),
    };
    // Each element is read as a byte as it is given: reading it may
    // change what is yet to come.
    let mut out = vec![];
    while let Some(element) = i.step(&mut steps)? {
        match u8::try_from(crate::library::sys_module::index(i, &element)?) {
            Ok(byte) => out.push(byte),
            Err(_) => return Err(fail(i, ErrorKind::Value, "bytes must be in range(0, 256)")),
        }
    }
    Ok(out.into())
}

/// `bytes.maketrans(from, to)`: the table `translate` takes, mapping each
/// byte of `from` to the byte of `to` at the same place.
pub(crate) fn maketrans(i: &mut Interpreter, a: Arguments) -> Outcome {
    let from = arg(i, &a, 0, "frm")?;
    let to = arg(i, &a, 1, "to")?;
    let (from, to) = (bytes_required(i, &from)?, bytes_required(i, &to)?);
    if from.len() != to.len() {
        return Err(fail(
            i,
            ErrorKind::Value,
            "maketrans arguments must have same length",
        ));
    }
    let mut table: Vec<u8> = (0..=255).collect();
    for (&f, &t) in from.iter().zip(to.iter()) {
        table[usize::from(f)] = t;
    }
    Ok(Value::bytes(table))
}

/// `b.translate(table, delete=b'')`: each byte not in `delete` as `table`
/// maps it (kept as it is when the table is None).
fn translate(i: &mut Interpreter, b: &[u8], a: Arguments) -> Outcome {
    let table = arg(i, &a, 0, "table")?;
    let table = match table {
        Value::None => None,
        t => Some(bytes_required(i, &t)?),
    };
    if table.as_ref().is_some_and(|t| t.len() != 256) {
        return Err(fail(
            i,
            ErrorKind::Value,
            "translation table must be 256 characters long",
        ));
    }
    let delete = match opt(&a, 1, "delete") {
        Some(d) => bytes_required(i, &d)?.to_vec(),
        None => vec![],
    };
    Ok(Value::bytes(
        b.iter()
            .filter(|c| !delete.contains(c))
            .map(|&c| table.as_ref().map_or(c, |t| t[usize::from(c)]))
            .collect::<Vec<u8>>(),
    ))
}
