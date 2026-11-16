//! The `re` module. Patterns compile through fancy-regex, with Python's
//! syntax and flags (see [`PyRegex`]); matches, groups and replacement
//! templates follow Python here.

use crate::library::builtins::raise;
use crate::library::exceptions::Exceptions;
use crate::library::format::py_str;
use crate::library::helpers::{Outcome, arg, fail, integer, method, native, opt, text};
use crate::library::modules::module_of;
use crate::library::pattern_place::PatternPlace;
use crate::library::py_match::PyMatch;
use crate::library::py_pattern::PyPattern;
use crate::library::py_regex::{ASCII, DOTALL, IGNORECASE, MULTILINE, PyRegex, Spans, VERBOSE};
use std::cell::RefCell;
use std::rc::Rc;
use stdpython::stdlib::re::escape;
use uast_eval::{Arguments, Class, ErrorKind, Exception, Interpreter, Map, Native, Value};

/// The name of the class a bad pattern raises.
const PATTERN_ERROR: &str = "PatternError";
const LOCALE: i128 = 4;
const UNICODE: i128 = 32;

/// What a match must cover.
#[derive(Clone, Copy, PartialEq)]
enum Anchor {
    Start,
    Anywhere,
    Whole,
}

pub(crate) fn module(exceptions: &Exceptions) -> Map {
    // What a bad pattern raises: the module's own class, `re.error` by
    // its older name.
    let mut members = Map::new();
    members.insert_str("__init__", Native::method("__init__", pattern_error));
    let error = Rc::new(Class {
        name: PATTERN_ERROR.into(),
        bases: vec![exceptions.classes["Exception"].clone()],
        members: RefCell::new(members),
        constructor: "__init__".into(),
        resolution: Default::default(),
    });
    let mut entries: Vec<(&str, Value)> = vec![
        (
            "compile",
            native("compile", |i, a| {
                let p = arg(i, &a, 0, "pattern")?;
                let flags = flags(i, &a, 1)?;
                pattern(i, &p, flags)
            }),
        ),
        (
            "escape",
            native("escape", |i, a| {
                let p = arg(i, &a, 0, "pattern")?;
                let (p, bytes) = text_or_bytes(i, &p)?;
                Ok(piece(bytes, &escape(&p)))
            }),
        ),
        ("purge", native("purge", |_, _| Ok(Value::None))),
        ("error", Value::Class(error.clone())),
        (PATTERN_ERROR, Value::Class(error)),
    ];
    let functions: &[(&str, Operation, usize)] = &[
        ("match", |i, p, a, b| find(i, p, a, b, Anchor::Start), 2),
        ("search", |i, p, a, b| find(i, p, a, b, Anchor::Anywhere), 2),
        ("fullmatch", |i, p, a, b| find(i, p, a, b, Anchor::Whole), 2),
        ("findall", |i, p, a, b| findall(i, p, a, b, false), 2),
        ("finditer", |i, p, a, b| findall(i, p, a, b, true), 2),
        ("sub", |i, p, a, b| sub(i, p, a, b, false), 4),
        ("subn", |i, p, a, b| sub(i, p, a, b, true), 4),
        ("split", split, 3),
    ];
    for &(name, operation, flags_at) in functions {
        entries.push((
            name,
            native(name, move |i, a| {
                let p = arg(i, &a, 0, "pattern")?;
                let flags = flags(i, &a, flags_at)?;
                let compiled = pattern(i, &p, flags)?;
                let Some(p) = compiled.opaque::<PyPattern>() else {
                    unreachable!()
                };
                // The flags are the pattern's now; what follows the string
                // in a pattern's method (pos, endpos) is not given here.
                let mut a = a;
                a.positional.truncate(flags_at);
                a.keywords.retain(|(k, _)| &**k != "flags");
                operation(i, p, &a, 1)
            }),
        ));
    }
    let flags: [(&[&str], i128); 8] = [
        (&["I", "IGNORECASE"], IGNORECASE),
        (&["L", "LOCALE"], LOCALE),
        (&["M", "MULTILINE"], MULTILINE),
        (&["S", "DOTALL"], DOTALL),
        (&["U", "UNICODE"], UNICODE),
        (&["X", "VERBOSE"], VERBOSE),
        (&["A", "ASCII"], ASCII),
        (&["NOFLAG"], 0),
    ];
    for (names, value) in flags {
        for &name in names {
            entries.push((name, Value::Int(value)));
        }
    }
    module_of("re", entries)
}

/// An operation on a compiled pattern, whose other arguments start at the
/// given position.
type Operation = fn(&mut Interpreter, &PyPattern, &Arguments, usize) -> Outcome;

/// Bytes as the string of their Latin-1 characters, so that a bytes
/// pattern or subject is matched by the same engine, one character a byte.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// A pattern's or subject's text, and whether it was bytes.
fn text_or_bytes(i: &mut Interpreter, v: &Value) -> Result<(Rc<str>, bool), Exception> {
    // Bytes, or what a buffer of them holds now (a bytearray, a view).
    match crate::library::bytes_methods::bytes_like(i, v)? {
        Some(bytes) => Ok((latin1(&bytes).into(), true)),
        None => Ok((text(i, v)?, false)),
    }
}

/// The subject `v` a pattern is matched against, which must be bytes for
/// a bytes pattern and text for a text one.
fn subject_of(i: &mut Interpreter, p: &PyPattern, v: &Value) -> Result<Rc<str>, Exception> {
    // What is neither text nor one run of bytes is refused as neither.
    let Ok((s, bytes)) = text_or_bytes(i, v) else {
        let class = crate::library::sys_module::class_name(i, v);
        let message = format!("expected string or bytes-like object, got '{class}'");
        return Err(fail(i, ErrorKind::Type, message));
    };
    if bytes != p.bytes {
        let message = if p.bytes {
            "cannot use a bytes pattern on a string-like object"
        } else {
            "cannot use a string pattern on a bytes-like object"
        };
        return Err(fail(i, ErrorKind::Type, message));
    }
    Ok(s)
}

/// A piece of a match: a string, or bytes again when what was matched was.
pub(crate) fn piece(bytes: bool, s: &str) -> Value {
    if bytes {
        Value::Bytes(
            s.chars()
                .map(|c| c as u32 as u8)
                .collect::<Vec<u8>>()
                .into(),
        )
    } else {
        Value::str(s)
    }
}

fn flags(i: &mut Interpreter, a: &Arguments, at: usize) -> Result<i128, Exception> {
    match opt(a, at, "flags") {
        Some(v) => integer(i, &v),
        None => Ok(0),
    }
}

/// The compiled form of `p`, a pattern string or one already compiled.
fn pattern(i: &mut Interpreter, p: &Value, flags: i128) -> Outcome {
    if p.opaque::<PyPattern>().is_some() {
        return Ok(p.clone());
    }
    let (source, bytes) = text_or_bytes(i, p)?;
    let source = source.to_string();
    // A bytes pattern's classes are ASCII's; a text pattern's are
    // Unicode's unless ASCII is asked for, which `flags` reports as Python
    // does.
    let regex = build(i, &source, if bytes { flags | 256 } else { flags }, false)?;
    // Flags the pattern sets at its start are reported with the others.
    let flags = flags | crate::library::py_regex::inline_flags(&source);
    let flags = if bytes || flags & 256 != 0 {
        flags
    } else {
        flags | 32
    };
    Ok(Value::Opaque(Rc::new(PyPattern {
        regex,
        pattern: source,
        flags,
        bytes,
    })))
}

fn build(
    i: &mut Interpreter,
    source: &str,
    flags: i128,
    whole: bool,
) -> Result<PyRegex, Exception> {
    PyRegex::compile(source, flags, whole).map_err(|message| {
        let class = i.import("re").and_then(|re| i.member(&re, PATTERN_ERROR));
        // The compiler says where it stopped reading its own form of the
        // pattern, which is not where CPython says the pattern is wrong:
        // the error has no position, as CPython's have when they have none.
        let made = class.and_then(|class| {
            let given = vec![Value::str(&message), Value::str(source)];
            i.call(&class, Arguments::new(given))
        });
        match made {
            Ok(error) => Exception::raised(error),
            Err(failed) => failed,
        }
    })
}

/// `PatternError(msg, pattern=None, pos=None)`: what is wrong, the
/// pattern, and where in it, which with a pattern is also a line and a
/// column and part of the message.
fn pattern_error(i: &mut Interpreter, a: Arguments) -> Outcome {
    let Some(Value::Object(error)) = a.positional.first() else {
        return Err(fail(
            i,
            ErrorKind::Type,
            "PatternError.__init__ of no object",
        ));
    };
    let given = Arguments {
        positional: a.positional[1..].to_vec(),
        keywords: a.keywords.clone(),
    };
    let msg = arg(i, &given, 0, "msg")?;
    let pattern = opt(&given, 1, "pattern").unwrap_or(Value::None);
    let pos = opt(&given, 2, "pos").unwrap_or(Value::None);
    // With a pattern and a position the message says where, and for a
    // pattern of several lines on which line and column.
    let located = match (&pattern, &pos) {
        (Value::None, _) | (_, Value::None) => None,
        _ => Some(location(i, &pattern, &pos)?),
    };
    let (line, column, shown) = match located {
        Some(place) => {
            let shown = place.said(&py_str(i, &msg)?);
            (
                Value::Int(place.line),
                Value::Int(place.column),
                Value::str(shown),
            )
        }
        None => (Value::None, Value::None, msg.clone()),
    };
    let mut fields = error.fields.borrow_mut();
    fields.insert_str("msg", msg);
    fields.insert_str("pattern", pattern);
    fields.insert_str("pos", pos);
    fields.insert_str("lineno", line);
    fields.insert_str("colno", column);
    fields.insert_str("args", Value::tuple(vec![shown]));
    Ok(Value::None)
}

/// Where the position `pos` is in `pattern`. What is no position or no
/// pattern is refused as CPython's `PatternError.__init__` comes to
/// refuse it: a position that is no number, then a pattern that is no
/// text, then a position that is no whole number.
fn location(i: &mut Interpreter, pattern: &Value, pos: &Value) -> Result<PatternPlace, Exception> {
    let class = crate::library::sys_module::class_name;
    // A value of a class deriving from `str`, `bytes` or `int` is the
    // text or the number it keeps, and one of the library's buffers is
    // its bytes.
    let pattern = &match i.host().unwrap(pattern) {
        Some(kept) => kept,
        None => match crate::library::bytes_methods::buffer_bytes(i, pattern)? {
            Some(bytes) => Value::Bytes(bytes),
            None => pattern.clone(),
        },
    };
    let pos = &i.host().unwrap(pos).unwrap_or_else(|| pos.clone());
    let at = match pos {
        Value::Int(at) => Some(*at),
        Value::Bool(at) => Some(i128::from(*at)),
        Value::Float(_) => None,
        other => {
            let message = format!(
                "%d format: a real number is required, not {}",
                class(i, other)
            );
            return Err(fail(i, ErrorKind::Type, message));
        }
    };
    // Whether each character of the pattern is a newline.
    let newlines: Vec<bool> = match pattern {
        Value::Str(text) => text.chars().map(|c| c == '\n').collect(),
        Value::Bytes(bytes) => bytes.iter().map(|b| *b == b'\n').collect(),
        Value::List(_) | Value::Tuple(_) => {
            let message = format!(
                "{}.count() takes exactly one argument (3 given)",
                class(i, pattern)
            );
            return Err(fail(i, ErrorKind::Type, message));
        }
        other => {
            let message = format!("'{}' object has no attribute 'count'", class(i, other));
            return Err(fail(i, ErrorKind::Attribute, message));
        }
    };
    let Some(at) = at else {
        let message = "slice indices must be integers or None or have an __index__ method";
        return Err(fail(i, ErrorKind::Type, message));
    };
    Ok(PatternPlace::of(&newlines, at))
}

/// The first match of `regex` in `haystack` at or after `pos`.
fn spans_at(
    i: &mut Interpreter,
    regex: &PyRegex,
    haystack: &str,
    pos: usize,
) -> Result<Option<Spans>, Exception> {
    regex
        .spans_at(haystack, pos)
        .map_err(|e| fail(i, ErrorKind::Runtime, e))
}

/// The methods and attributes of a compiled pattern.
pub(crate) fn pattern_member(value: &Value, p: &PyPattern, name: &str) -> Option<Value> {
    let operation: Operation = match name {
        "pattern" => return Some(piece(p.bytes, &p.pattern)),
        "flags" => return Some(Value::Int(p.flags)),
        "groups" => return Some(Value::Int(p.regex.groups() as i128)),
        "groupindex" => {
            let mut m = Map::data();
            for (n, group) in p.regex.names().iter().enumerate() {
                if let Some(group) = group {
                    m.insert_str(group, Value::Int(n as i128));
                }
            }
            return Some(Value::map(m));
        }
        "match" => |i, p, a, b| find(i, p, a, b, Anchor::Start),
        "search" => |i, p, a, b| find(i, p, a, b, Anchor::Anywhere),
        "fullmatch" => |i, p, a, b| find(i, p, a, b, Anchor::Whole),
        "findall" => |i, p, a, b| findall(i, p, a, b, false),
        "finditer" => |i, p, a, b| findall(i, p, a, b, true),
        "sub" => |i, p, a, b| sub(i, p, a, b, false),
        "subn" => |i, p, a, b| sub(i, p, a, b, true),
        "split" => split,
        _ => return None,
    };
    Some(method(name, value, move |i, r, a| {
        let Some(p) = r.opaque::<PyPattern>() else {
            unreachable!()
        };
        operation(i, p, &a, 0)
    }))
}

/// The byte offset of character `n` of `s`, clamped to its end.
fn byte_of(s: &str, n: usize) -> usize {
    if s.is_ascii() {
        return n.min(s.len());
    }
    s.char_indices().nth(n).map_or(s.len(), |(b, _)| b)
}

fn chars_before(s: &str, byte: usize) -> usize {
    let before = &s[..byte];
    if before.is_ascii() {
        return byte;
    }
    before.chars().count()
}

/// The subject at `at` and the `pos`/`endpos` window after it, in bytes.
fn subject(
    i: &mut Interpreter,
    p: &PyPattern,
    a: &Arguments,
    at: usize,
) -> Result<(Rc<str>, usize, usize), Exception> {
    let s = arg(i, a, at, "string")?;
    let s = subject_of(i, p, &s)?;
    let length = s.chars().count();
    let window = |v: Option<Value>, i: &mut Interpreter, default: usize| match v {
        Some(v) => integer(i, &v).map(|n| n.clamp(0, length as i128) as usize),
        None => Ok(default),
    };
    let pos = window(opt(a, at + 1, "pos"), i, 0)?;
    let endpos = window(opt(a, at + 2, "endpos"), i, length)?;
    Ok((s.clone(), byte_of(&s, pos), byte_of(&s, endpos.max(pos))))
}

fn make(p: &PyPattern, s: &Rc<str>, spans: Spans, pos: usize, endpos: usize) -> Value {
    let regex = &p.regex;
    Value::Opaque(Rc::new(PyMatch {
        bytes: p.bytes,
        string: s.clone(),
        last: regex.last_index(&spans),
        groups: spans,
        names: regex.names().to_vec(),
        pos,
        endpos,
    }))
}

/// The span of the whole match.
fn whole(spans: &Spans) -> (usize, usize) {
    spans[0].expect("group 0 always takes part")
}

fn find(i: &mut Interpreter, p: &PyPattern, a: &Arguments, at: usize, anchor: Anchor) -> Outcome {
    let (s, pos, endpos) = subject(i, p, a, at)?;
    let haystack = &s[..endpos];
    let found = match anchor {
        Anchor::Anywhere => spans_at(i, &p.regex, haystack, pos)?,
        Anchor::Start | Anchor::Whole => p
            .regex
            .spans_from(haystack, pos, anchor == Anchor::Whole)
            .map_err(|e| fail(i, ErrorKind::Runtime, e))?,
    };
    let Some(spans) = found else {
        return Ok(Value::None);
    };
    Ok(make(p, &s, spans, pos, endpos))
}

fn findall(i: &mut Interpreter, p: &PyPattern, a: &Arguments, at: usize, iterate: bool) -> Outcome {
    let (s, pos, endpos) = subject(i, p, a, at)?;
    let haystack = &s[..endpos];
    let mut out = vec![];
    let mut start = pos;
    while start <= haystack.len() {
        let Some(spans) = spans_at(i, &p.regex, haystack, start)? else {
            break;
        };
        let (from, to) = whole(&spans);
        if iterate {
            out.push(make(p, &s, spans, pos, endpos));
        } else {
            let group = |n: usize| piece(p.bytes, spans[n].map_or("", |(a, b)| &haystack[a..b]));
            out.push(match spans.len() {
                1 => group(0),
                2 => group(1),
                n => Value::tuple((1..n).map(group).collect()),
            });
        }
        start = if to == from {
            // Step past an empty match by one character.
            to + haystack[to..].chars().next().map_or(1, char::len_utf8)
        } else {
            to
        };
    }
    Ok(Value::list(out))
}

fn sub(i: &mut Interpreter, p: &PyPattern, a: &Arguments, at: usize, counted: bool) -> Outcome {
    let replacement = arg(i, a, at, "repl")?;
    // A template is text or bytes: an object of a class deriving from
    // either is what it keeps, and a buffer of bytes what it holds now.
    let replacement = match &replacement {
        Value::Object(_) => match crate::library::bytes_methods::bytes_like(i, &replacement)? {
            Some(bytes) => Value::Bytes(bytes),
            None => match i.host().unwrap(&replacement) {
                Some(kept @ Value::Str(_)) => kept,
                _ => replacement,
            },
        },
        _ => replacement,
    };
    let s = arg(i, a, at + 1, "string")?;
    let s = subject_of(i, p, &s)?;
    let limit = match opt(a, at + 2, "count") {
        Some(v) => integer(i, &v)?,
        None => 0,
    };
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    let mut made = 0i128;
    let mut start = 0;
    while start <= s.len() && (limit == 0 || made < limit) {
        let Some(spans) = spans_at(i, &p.regex, &s, start)? else {
            break;
        };
        let (from, to) = whole(&spans);
        out.push_str(&s[last..from]);
        let found = make(p, &s, spans, 0, s.len());
        let piece = match &replacement {
            Value::Str(template) => {
                let Some(m) = found.opaque::<PyMatch>() else {
                    unreachable!()
                };
                expand(i, m, template)?
            }
            Value::Bytes(template) => {
                let Some(m) = found.opaque::<PyMatch>() else {
                    unreachable!()
                };
                expand(i, m, &latin1(template))?
            }
            callable => {
                let v = i.call(callable, Arguments::new(vec![found.clone()]))?;
                text_or_bytes(i, &v)?.0.to_string()
            }
        };
        out.push_str(&piece);
        last = to;
        made += 1;
        if to == from {
            let next = s[to..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&s[to..(to + next).min(s.len())]);
            last = (to + next).min(s.len());
            start = to + next;
        } else {
            start = to;
        }
    }
    if last < s.len() {
        out.push_str(&s[last..]);
    }
    let result = piece(p.bytes, &out);
    Ok(if counted {
        Value::tuple(vec![result, Value::Int(made)])
    } else {
        result
    })
}

fn split(i: &mut Interpreter, p: &PyPattern, a: &Arguments, at: usize) -> Outcome {
    let s = arg(i, a, at, "string")?;
    let s = subject_of(i, p, &s)?;
    let limit = match opt(a, at + 1, "maxsplit") {
        Some(v) => integer(i, &v)?,
        None => 0,
    };
    let mut out = vec![];
    let mut last = 0;
    let mut made = 0i128;
    let mut start = 0;
    while start <= s.len() && (limit == 0 || made < limit) {
        let Some(spans) = spans_at(i, &p.regex, &s, start)? else {
            break;
        };
        let (from, to) = whole(&spans);
        if from == to && from == s.len() {
            break;
        }
        out.push(piece(p.bytes, &s[last..from]));
        for span in &spans[1..] {
            out.push(span.map_or(Value::None, |(a, b)| piece(p.bytes, &s[a..b])));
        }
        last = to;
        made += 1;
        start = if to == from {
            to + s[to..].chars().next().map_or(1, char::len_utf8)
        } else {
            to
        };
    }
    out.push(piece(p.bytes, &s[last..]));
    Ok(Value::list(out))
}

/// A replacement template with the match's groups put in.
fn expand(i: &mut Interpreter, m: &PyMatch, template: &str) -> Result<String, Exception> {
    let mut out = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(d) if d.is_ascii_digit() => {
                let mut number = d.to_string();
                if let Some(&e) = chars.peek()
                    && e.is_ascii_digit()
                {
                    number.push(e);
                    chars.next();
                }
                let n: usize = number.parse().unwrap_or(0);
                out.push_str(&group_text(i, m, n)?);
            }
            Some('g') if chars.peek() == Some(&'<') => {
                chars.next();
                let name: String = chars.by_ref().take_while(|&c| c != '>').collect();
                let n = group_number(i, m, &Value::str(&name))?;
                out.push_str(&group_text(i, m, n)?);
            }
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\x0c'),
            Some('v') => out.push('\x0b'),
            Some('a') => out.push('\x07'),
            Some('b') => out.push('\x08'),
            Some('\\') => out.push('\\'),
            Some(other) if other.is_ascii_alphabetic() => {
                return Err(raise(
                    i,
                    "ValueError",
                    vec![Value::str(format!("bad escape \\{other}"))],
                ));
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => {
                return Err(raise(
                    i,
                    "ValueError",
                    vec![Value::str("bad escape (end of pattern)")],
                ));
            }
        }
    }
    Ok(out)
}

fn group_number(i: &mut Interpreter, m: &PyMatch, g: &Value) -> Result<usize, Exception> {
    let n = match g {
        Value::Str(name) => match name.parse::<usize>() {
            Ok(n) => Some(n),
            Err(_) => m.names.iter().position(|n| n.as_deref() == Some(&**name)),
        },
        other => usize::try_from(integer(i, other)?).ok(),
    };
    match n {
        Some(n) if n < m.groups.len() => Ok(n),
        _ => Err(fail(i, ErrorKind::Index, "no such group")),
    }
}

fn group_text(i: &mut Interpreter, m: &PyMatch, n: usize) -> Result<String, Exception> {
    match m.groups.get(n) {
        Some(group) => Ok(group.map_or(String::new(), |(a, b)| m.string[a..b].to_string())),
        None => Err(fail(
            i,
            ErrorKind::Value,
            format!("invalid group reference {n}"),
        )),
    }
}

fn group_value(m: &PyMatch, n: usize, default: &Value) -> Value {
    match m.groups[n] {
        Some((a, b)) => piece(m.bytes, &m.string[a..b]),
        None => default.clone(),
    }
}

/// The methods and attributes of a match.
pub(crate) fn match_member(value: &Value, m: &PyMatch, name: &str) -> Option<Value> {
    match name {
        "string" => return Some(piece(m.bytes, &m.string)),
        "pos" => return Some(Value::Int(chars_before(&m.string, m.pos) as i128)),
        "endpos" => return Some(Value::Int(chars_before(&m.string, m.endpos) as i128)),
        "lastindex" => {
            return Some(m.last.map_or(Value::None, |n| Value::Int(n as i128)));
        }
        "lastgroup" => {
            let name = m.last.and_then(|n| m.names.get(n).cloned().flatten());
            return Some(name.map_or(Value::None, Value::str));
        }
        _ => {}
    }
    let body: fn(&mut Interpreter, &PyMatch, Arguments) -> Outcome = match name {
        "group" | "__getitem__" => |i, m, a| {
            if a.positional.is_empty() {
                return Ok(group_value(m, 0, &Value::None));
            }
            let mut out = vec![];
            for g in &a.positional {
                let n = group_number(i, m, g)?;
                out.push(group_value(m, n, &Value::None));
            }
            Ok(if out.len() == 1 {
                out.remove(0)
            } else {
                Value::tuple(out)
            })
        },
        "groups" => |_, m, a| {
            let default = a.get(0, "default").cloned().unwrap_or(Value::None);
            Ok(Value::tuple(
                (1..m.groups.len())
                    .map(|n| group_value(m, n, &default))
                    .collect(),
            ))
        },
        "groupdict" => |_, m, a| {
            let default = a.get(0, "default").cloned().unwrap_or(Value::None);
            let mut out = Map::data();
            for (n, name) in m.names.iter().enumerate() {
                if let Some(name) = name {
                    out.insert_str(name, group_value(m, n, &default));
                }
            }
            Ok(Value::map(out))
        },
        "start" | "end" | "span" => |_, _, _| unreachable!(),
        "expand" => |i, m, a| {
            let t = arg(i, &a, 0, "template")?;
            let t = text(i, &t)?;
            Ok(piece(m.bytes, &expand(i, m, &t)?))
        },
        _ => return None,
    };
    let which = name.to_string();
    Some(method(name, value, move |i, r, a| {
        let Some(m) = r.opaque::<PyMatch>() else {
            unreachable!()
        };
        if matches!(which.as_str(), "start" | "end" | "span") {
            let n = match a.positional.first() {
                Some(g) => group_number(i, m, g)?,
                None => 0,
            };
            let (start, end) = match m.groups[n] {
                Some((a, b)) => (
                    chars_before(&m.string, a) as i128,
                    chars_before(&m.string, b) as i128,
                ),
                None => (-1, -1),
            };
            return Ok(match which.as_str() {
                "start" => Value::Int(start),
                "end" => Value::Int(end),
                _ => Value::tuple(vec![Value::Int(start), Value::Int(end)]),
            });
        }
        body(i, m, a)
    }))
}
