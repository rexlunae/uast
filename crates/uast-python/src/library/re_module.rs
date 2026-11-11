//! The `re` module. Patterns compile through rython's `stdpython` (the
//! regex crate, with Python's flags); matches, groups and replacement
//! templates follow Python here.

use crate::library::builtins::raise;
use crate::library::exceptions::Exceptions;
use crate::library::helpers::{Outcome, arg, fail, integer, method, native, opt, text};
use crate::library::modules::module_of;
use crate::library::py_match::PyMatch;
use crate::library::py_pattern::PyPattern;
use std::rc::Rc;
use stdpython::stdlib::re::{Regex, compile, escape};
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Map, Value};

const IGNORECASE: i128 = 2;
const LOCALE: i128 = 4;
const MULTILINE: i128 = 8;
const DOTALL: i128 = 16;
const UNICODE: i128 = 32;
const VERBOSE: i128 = 64;
const ASCII: i128 = 256;

/// What a match must cover.
#[derive(Clone, Copy, PartialEq)]
enum Anchor {
    Start,
    Anywhere,
    Whole,
}

pub(crate) fn module(exceptions: &Exceptions) -> Map {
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
                Ok(Value::str(escape(&*text(i, &p)?)))
            }),
        ),
        ("purge", native("purge", |_, _| Ok(Value::None))),
        // Bad patterns raise ValueError, which `except re.error` takes.
        (
            "error",
            Value::Class(exceptions.classes["ValueError"].clone()),
        ),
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
                operation(i, p, &a, 1)
            }),
        ));
    }
    for (names, value) in [
        (["I", "IGNORECASE"], IGNORECASE),
        (["L", "LOCALE"], LOCALE),
        (["M", "MULTILINE"], MULTILINE),
        (["S", "DOTALL"], DOTALL),
        (["U", "UNICODE"], UNICODE),
        (["X", "VERBOSE"], VERBOSE),
        (["A", "ASCII"], ASCII),
    ] {
        for name in names {
            entries.push((name, Value::Int(value)));
        }
    }
    module_of("re", entries)
}

/// An operation on a compiled pattern, whose other arguments start at the
/// given position.
type Operation = fn(&mut Interpreter, &PyPattern, &Arguments, usize) -> Outcome;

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
    let source = text(i, p)?.to_string();
    let regex = build(i, &source, flags)?;
    Ok(Value::Opaque(Rc::new(PyPattern {
        regex,
        pattern: source,
        flags,
    })))
}

fn build(i: &mut Interpreter, source: &str, flags: i128) -> Result<Regex, Exception> {
    let mut letters = String::new();
    for (bit, letter) in [
        (IGNORECASE, 'i'),
        (MULTILINE, 'm'),
        (DOTALL, 's'),
        (VERBOSE, 'x'),
    ] {
        if flags & bit != 0 {
            letters.push(letter);
        }
    }
    if flags & ASCII != 0 {
        letters.push_str("-u");
    }
    compile(source, &letters).map_err(|e| raise(i, "ValueError", vec![Value::str(e.message)]))
}

/// The methods and attributes of a compiled pattern.
pub(crate) fn pattern_member(value: &Value, p: &PyPattern, name: &str) -> Option<Value> {
    let operation: Operation = match name {
        "pattern" => return Some(Value::str(&p.pattern)),
        "flags" => return Some(Value::Int(p.flags)),
        "groups" => return Some(Value::Int(p.regex.captures_len() as i128 - 1)),
        "groupindex" => {
            let mut m = Map::new();
            for (n, group) in p.regex.capture_names().enumerate() {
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
    s.char_indices().nth(n).map_or(s.len(), |(b, _)| b)
}

fn chars_before(s: &str, byte: usize) -> usize {
    s[..byte].chars().count()
}

/// The subject at `at` and the `pos`/`endpos` window after it, in bytes.
fn subject(
    i: &mut Interpreter,
    a: &Arguments,
    at: usize,
) -> Result<(Rc<str>, usize, usize), Exception> {
    let s = arg(i, a, at, "string")?;
    let s = text(i, &s)?;
    let length = s.chars().count();
    let window = |v: Option<Value>, i: &mut Interpreter, default: usize| match v {
        Some(v) => integer(i, &v).map(|n| n.clamp(0, length as i128) as usize),
        None => Ok(default),
    };
    let pos = window(opt(a, at + 1, "pos"), i, 0)?;
    let endpos = window(opt(a, at + 2, "endpos"), i, length)?;
    Ok((s.clone(), byte_of(&s, pos), byte_of(&s, endpos.max(pos))))
}

fn make(regex: &Regex, s: &Rc<str>, caps: &regex::Captures, pos: usize, endpos: usize) -> Value {
    Value::Opaque(Rc::new(PyMatch {
        string: s.clone(),
        groups: (0..caps.len())
            .map(|n| caps.get(n).map(|m| (m.start(), m.end())))
            .collect(),
        names: regex.capture_names().map(|n| n.map(String::from)).collect(),
        pos,
        endpos,
    }))
}

fn find(i: &mut Interpreter, p: &PyPattern, a: &Arguments, at: usize, anchor: Anchor) -> Outcome {
    let (s, pos, endpos) = subject(i, a, at)?;
    let haystack = &s[..endpos];
    let regex = if anchor == Anchor::Whole {
        build(i, &format!(r"(?:{})\z", p.pattern), p.flags)?
    } else {
        p.regex.clone()
    };
    let Some(caps) = regex.captures_at(haystack, pos) else {
        return Ok(Value::None);
    };
    let whole = caps.get(0).expect("group 0 always takes part");
    if anchor != Anchor::Anywhere && whole.start() != pos {
        return Ok(Value::None);
    }
    Ok(make(&p.regex, &s, &caps, pos, endpos))
}

fn findall(i: &mut Interpreter, p: &PyPattern, a: &Arguments, at: usize, iterate: bool) -> Outcome {
    let (s, pos, endpos) = subject(i, a, at)?;
    let haystack = &s[..endpos];
    let mut out = vec![];
    let mut start = pos;
    while start <= haystack.len() {
        let Some(caps) = p.regex.captures_at(haystack, start) else {
            break;
        };
        let whole = caps.get(0).expect("group 0 always takes part");
        if iterate {
            out.push(make(&p.regex, &s, &caps, pos, endpos));
        } else {
            let group = |n: usize| Value::str(caps.get(n).map_or("", |m| m.as_str()));
            out.push(match caps.len() {
                1 => group(0),
                2 => group(1),
                n => Value::tuple((1..n).map(group).collect()),
            });
        }
        start = if whole.end() == whole.start() {
            // Step past an empty match by one character.
            whole.end()
                + haystack[whole.end()..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8)
        } else {
            whole.end()
        };
    }
    Ok(Value::list(out))
}

fn sub(i: &mut Interpreter, p: &PyPattern, a: &Arguments, at: usize, counted: bool) -> Outcome {
    let replacement = arg(i, a, at, "repl")?;
    let s = arg(i, a, at + 1, "string")?;
    let s = text(i, &s)?;
    let limit = match opt(a, at + 2, "count") {
        Some(v) => integer(i, &v)?,
        None => 0,
    };
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    let mut made = 0i128;
    let mut start = 0;
    while start <= s.len() && (limit == 0 || made < limit) {
        let Some(caps) = p.regex.captures_at(&s, start) else {
            break;
        };
        let whole = caps.get(0).expect("group 0 always takes part");
        out.push_str(&s[last..whole.start()]);
        let found = make(&p.regex, &s, &caps, 0, s.len());
        let piece = match &replacement {
            Value::Str(template) => {
                let Some(m) = found.opaque::<PyMatch>() else {
                    unreachable!()
                };
                expand(i, m, template)?
            }
            callable => {
                let v = i.call(callable, Arguments::new(vec![found.clone()]))?;
                text(i, &v)?.to_string()
            }
        };
        out.push_str(&piece);
        last = whole.end();
        made += 1;
        if whole.end() == whole.start() {
            let next = s[whole.end()..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&s[whole.end()..(whole.end() + next).min(s.len())]);
            last = (whole.end() + next).min(s.len());
            start = whole.end() + next;
        } else {
            start = whole.end();
        }
    }
    if last < s.len() {
        out.push_str(&s[last..]);
    }
    let result = Value::str(out);
    Ok(if counted {
        Value::tuple(vec![result, Value::Int(made)])
    } else {
        result
    })
}

fn split(i: &mut Interpreter, p: &PyPattern, a: &Arguments, at: usize) -> Outcome {
    let s = arg(i, a, at, "string")?;
    let s = text(i, &s)?;
    let limit = match opt(a, at + 1, "maxsplit") {
        Some(v) => integer(i, &v)?,
        None => 0,
    };
    let mut out = vec![];
    let mut last = 0;
    let mut made = 0i128;
    let mut start = 0;
    while start <= s.len() && (limit == 0 || made < limit) {
        let Some(caps) = p.regex.captures_at(&s, start) else {
            break;
        };
        let whole = caps.get(0).expect("group 0 always takes part");
        if whole.start() == whole.end() && whole.start() == s.len() {
            break;
        }
        out.push(Value::str(&s[last..whole.start()]));
        for n in 1..caps.len() {
            out.push(caps.get(n).map_or(Value::None, |m| Value::str(m.as_str())));
        }
        last = whole.end();
        made += 1;
        start = if whole.end() == whole.start() {
            whole.end() + s[whole.end()..].chars().next().map_or(1, char::len_utf8)
        } else {
            whole.end()
        };
    }
    out.push(Value::str(&s[last..]));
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
        Some((a, b)) => Value::str(&m.string[a..b]),
        None => default.clone(),
    }
}

/// The methods and attributes of a match.
pub(crate) fn match_member(value: &Value, m: &PyMatch, name: &str) -> Option<Value> {
    match name {
        "string" => return Some(Value::Str(m.string.clone())),
        "pos" => return Some(Value::Int(chars_before(&m.string, m.pos) as i128)),
        "endpos" => return Some(Value::Int(chars_before(&m.string, m.endpos) as i128)),
        "lastindex" => {
            return Some(
                (1..m.groups.len())
                    .filter(|&n| m.groups[n].is_some())
                    .max_by_key(|&n| m.groups[n].map(|(_, end)| end))
                    .map_or(Value::None, |n| Value::Int(n as i128)),
            );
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
            let mut out = Map::new();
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
            Ok(Value::str(expand(i, m, &t)?))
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
