//! The methods of `bytes`, and encoding text to bytes.
//!
//! Most methods are those of `str` on the text with one character per byte
//! (Latin-1), whose results are turned back into bytes: what they do to
//! characters they do to bytes. Those that treat characters by Unicode's
//! classes (whitespace, case, line breaks) are written here, for bytes
//! know only ASCII's.

use crate::library::builtins::raise;
use crate::library::helpers::{Outcome, arg, fail, method, opt, text};
use crate::library::str_methods;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};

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
        "hex" => Some(|_, b, _| {
            Ok(Value::str(
                b.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            ))
        }),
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
        "splitlines" => Some(splitlines),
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
                        if let Some(n) = opt(&a, 1, "maxsplit")
                            && let Value::Int(n) = n
                            && n >= 0
                            && (n as usize) < parts.len()
                        {
                            parts = rejoin(b, parts, n as usize, reverse);
                        }
                        Ok(Value::list(parts))
                    }
                    Some(_) => through(i, b, if reverse { "rsplit" } else { "split" }, a),
                }
            }));
        }
        "startswith" | "endswith" | "join" | "replace" | "find" | "rfind" | "index" | "rindex"
        | "count" | "partition" | "rpartition" | "removeprefix" | "removesuffix" | "center"
        | "ljust" | "rjust" | "zfill" | "expandtabs" => None,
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

/// The bytes of `v`, an argument where bytes are wanted.
fn bytes_of(i: &mut Interpreter, v: &Value) -> Result<Rc<[u8]>, Exception> {
    match v {
        Value::Bytes(b) => Ok(b.clone()),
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
        Some(v) => Some(bytes_of(i, &v.clone())?),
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
    // `join` takes an iterable of bytes.
    let positional = if name == "join" {
        let parts = arg(i, &a, 0, "iterable")?;
        let mut texts = vec![];
        for part in i.elements(&parts)? {
            texts.push(Value::str(latin1(&bytes_of(i, &part)?)));
        }
        vec![Value::list(texts)]
    } else {
        let mut out = vec![];
        for v in &a.positional {
            out.push(to_text(i, v)?);
        }
        out
    };
    let mut keywords = vec![];
    for (k, v) in &a.keywords {
        keywords.push((k.clone(), to_text(i, v)?));
    }
    let result = i.call(
        &found,
        Arguments {
            positional,
            keywords,
        },
    )?;
    Ok(to_bytes(&result))
}

/// An argument for `str`'s method: bytes as text, tuples of them too, and
/// numbers as they are; text is refused, as bytes take none.
fn to_text(i: &mut Interpreter, v: &Value) -> Result<Value, Exception> {
    Ok(match v {
        Value::Bytes(b) => Value::str(latin1(b)),
        Value::Tuple(t) => {
            let mut out = vec![];
            for v in t.iter() {
                out.push(to_text(i, v)?);
            }
            Value::tuple(out)
        }
        Value::Str(_) => {
            return Err(fail(
                i,
                ErrorKind::Type,
                "a bytes-like object is required, not 'str'",
            ));
        }
        other => other.clone(),
    })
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

/// The encoding named `name`, as Python spells its names.
enum Encoding {
    Utf8,
    Ascii,
    Latin1,
}

fn encoding(i: &mut Interpreter, a: &Arguments) -> Result<Encoding, Exception> {
    let name = match opt(a, 0, "encoding") {
        Some(v) => text(i, &v)?.to_ascii_lowercase().replace('_', "-"),
        None => "utf-8".into(),
    };
    Ok(match name.as_str() {
        "utf-8" | "utf8" | "u8" => Encoding::Utf8,
        "ascii" | "us-ascii" => Encoding::Ascii,
        "latin-1" | "latin1" | "iso-8859-1" | "iso8859-1" | "l1" => Encoding::Latin1,
        other => {
            return Err(raise(
                i,
                "LookupError",
                vec![Value::str(format!("unknown encoding: {other}"))],
            ));
        }
    })
}

fn errors(i: &mut Interpreter, a: &Arguments) -> Result<String, Exception> {
    Ok(match opt(a, 1, "errors") {
        Some(v) => text(i, &v)?.to_string(),
        None => "strict".into(),
    })
}

/// `str.encode(encoding="utf-8", errors="strict")`.
pub(crate) fn encode(i: &mut Interpreter, s: &str, a: Arguments) -> Outcome {
    let encoding = encoding(i, &a)?;
    let errors = errors(i, &a)?;
    let limit = match encoding {
        Encoding::Utf8 => return Ok(Value::bytes(s.as_bytes())),
        Encoding::Ascii => 0x80,
        Encoding::Latin1 => 0x100,
    };
    let mut out = Vec::with_capacity(s.len());
    for (at, c) in s.chars().enumerate() {
        match u8::try_from(c as u32) {
            Ok(b) if u32::from(b) < limit => out.push(b),
            _ => match errors.as_str() {
                "ignore" => {}
                "replace" => out.push(b'?'),
                _ => {
                    return Err(raise(
                        i,
                        "UnicodeEncodeError",
                        vec![Value::str(format!(
                            "can't encode character {c:?} in position {at}"
                        ))],
                    ));
                }
            },
        }
    }
    Ok(Value::bytes(out))
}

/// `bytes.decode(encoding="utf-8", errors="strict")`.
fn decode(i: &mut Interpreter, b: &[u8], a: Arguments) -> Outcome {
    let encoding = encoding(i, &a)?;
    let errors = errors(i, &a)?;
    Ok(Value::str(match encoding {
        Encoding::Latin1 => latin1(b),
        Encoding::Utf8 => match std::str::from_utf8(b) {
            Ok(s) => s.to_string(),
            Err(e) => match errors.as_str() {
                "replace" => String::from_utf8_lossy(b).into_owned(),
                "ignore" => String::from_utf8_lossy(b).replace('\u{fffd}', ""),
                _ => {
                    return Err(raise(
                        i,
                        "UnicodeDecodeError",
                        vec![Value::str(format!(
                            "'utf-8' codec can't decode byte 0x{:02x} in position {}",
                            b[e.valid_up_to()],
                            e.valid_up_to()
                        ))],
                    ));
                }
            },
        },
        Encoding::Ascii => {
            let mut out = String::with_capacity(b.len());
            for (at, &c) in b.iter().enumerate() {
                if c.is_ascii() {
                    out.push(char::from(c));
                } else {
                    match errors.as_str() {
                        "ignore" => {}
                        "replace" => out.push('\u{fffd}'),
                        _ => {
                            return Err(raise(
                                i,
                                "UnicodeDecodeError",
                                vec![Value::str(format!(
                                    "'ascii' codec can't decode byte 0x{c:02x} in position {at}"
                                ))],
                            ));
                        }
                    }
                }
            }
            out
        }
    }))
}

/// `bytes(source, encoding, errors)`: empty, zeros, the integers of an
/// iterable, or text encoded.
pub(crate) fn construct(i: &mut Interpreter, a: Arguments) -> Outcome {
    let Some(source) = a.get(0, "source").cloned() else {
        return Ok(Value::bytes([]));
    };
    match source {
        Value::Bytes(_) => Ok(source),
        Value::Str(s) => {
            if a.get(1, "encoding").is_none() {
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    "string argument without an encoding",
                ));
            }
            let rest = Arguments {
                positional: a.positional.iter().skip(1).cloned().collect(),
                keywords: a.keywords.clone(),
            };
            encode(i, &s, rest)
        }
        Value::Int(n) => match usize::try_from(n) {
            Ok(n) => Ok(Value::bytes(vec![0; n])),
            Err(_) => Err(fail(i, ErrorKind::Value, "negative count")),
        },
        other => {
            let mut out = vec![];
            for v in i.elements(&other)? {
                match v {
                    Value::Int(n) if (0..256).contains(&n) => out.push(n as u8),
                    _ => {
                        return Err(fail(i, ErrorKind::Value, "bytes must be in range(0, 256)"));
                    }
                }
            }
            Ok(Value::bytes(out))
        }
    }
}
