//! The methods of `str`.

use crate::library::format::str_format;
use crate::library::helpers::{Outcome, arg, fail, integer, method, opt, slice_bound, text};
use std::ops::Range;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};

/// A method that looks between two places of the string it is given as
/// the program holds it.
type Placed = fn(&mut Interpreter, &Rc<str>, Arguments) -> Outcome;

/// The method `name` of the string `s`, bound to it.
pub(crate) fn member(s: &Rc<str>, name: &str) -> Option<Value> {
    let receiver = Value::Str(s.clone());
    // Those that look between two places of the string are given the
    // string as the program holds it, which the interpreter knows the
    // places of.
    let placed: Option<Placed> = match name {
        "startswith" => Some(|i, s, a| affix(i, s, a, true)),
        "endswith" => Some(|i, s, a| affix(i, s, a, false)),
        "find" => Some(|i, s, a| find(i, s, a, false, false)),
        "rfind" => Some(|i, s, a| find(i, s, a, true, false)),
        "index" => Some(|i, s, a| find(i, s, a, false, true)),
        "rindex" => Some(|i, s, a| find(i, s, a, true, true)),
        "count" => Some(count),
        _ => None,
    };
    if let Some(body) = placed {
        return Some(method(name, &receiver, move |i, r, a| {
            let Value::Str(s) = r else { unreachable!() };
            body(i, s, a)
        }));
    }
    let body: fn(&mut Interpreter, &str, Arguments) -> Outcome = match name {
        "join" => join,
        "split" => |i, s, a| split(i, s, a, false),
        "rsplit" => |i, s, a| split(i, s, a, true),
        "splitlines" => splitlines,
        "strip" => |i, s, a| strip(i, s, a, true, true),
        "lstrip" => |i, s, a| strip(i, s, a, true, false),
        "rstrip" => |i, s, a| strip(i, s, a, false, true),
        "replace" => replace,
        "lower" => |_, s, _| Ok(Value::str(s.to_lowercase())),
        "upper" => |_, s, _| Ok(Value::str(s.to_uppercase())),
        "casefold" => |_, s, _| Ok(Value::str(s.to_lowercase())),
        "swapcase" => |_, s, _| {
            Ok(Value::str(
                s.chars()
                    .flat_map(|c| -> Vec<char> {
                        if c.is_uppercase() {
                            c.to_lowercase().collect()
                        } else {
                            c.to_uppercase().collect()
                        }
                    })
                    .collect::<String>(),
            ))
        },
        "capitalize" => |_, s, _| {
            let mut chars = s.chars();
            Ok(Value::str(match chars.next() {
                Some(first) => first
                    .to_uppercase()
                    .chain(chars.as_str().to_lowercase().chars())
                    .collect(),
                None => String::new(),
            }))
        },
        "title" => |_, s, _| Ok(Value::str(title(s))),
        "format" => |i, s, a| str_format(i, s, &a),
        "format_map" => |i, s, a| {
            let mapping = arg(i, &a, 0, "mapping")?;
            let mapping = i.host().unwrap(&mapping).unwrap_or(mapping);
            let Value::Map(m) = &mapping else {
                return Err(fail(i, ErrorKind::Type, "format_map() needs a mapping"));
            };
            let mut given = Arguments::new(vec![]);
            for (k, v) in m.borrow().iter() {
                if let Value::Str(k) = k {
                    given.keywords.push((k.clone(), v.clone()));
                }
            }
            str_format(i, s, &given)
        },
        "translate" => translate,
        "maketrans" => |i, _, a| maketrans(i, a),
        "isprintable" => |_, s, _| {
            Ok(Value::Bool(s.chars().all(|c| {
                c == ' '
                    || !(c.is_control()
                        || c.is_whitespace()
                        || matches!(c, '\u{ad}' | '\u{2028}' | '\u{2029}'))
            })))
        },
        "istitle" => |_, s, _| {
            let mut cased = false;
            let mut after_cased = false;
            for c in s.chars() {
                if c.is_uppercase() {
                    if after_cased {
                        return Ok(Value::Bool(false));
                    }
                    after_cased = true;
                    cased = true;
                } else if c.is_lowercase() {
                    if !after_cased {
                        return Ok(Value::Bool(false));
                    }
                    cased = true;
                } else {
                    after_cased = false;
                }
            }
            Ok(Value::Bool(cased))
        },
        "partition" => |i, s, a| partition(i, s, a, false),
        "rpartition" => |i, s, a| partition(i, s, a, true),
        "isdigit" | "isdecimal" | "isnumeric" => |_, s, _| {
            Ok(Value::Bool(
                !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()),
            ))
        },
        "isalpha" => |_, s, _| {
            Ok(Value::Bool(
                !s.is_empty() && s.chars().all(char::is_alphabetic),
            ))
        },
        "isalnum" => |_, s, _| {
            Ok(Value::Bool(
                !s.is_empty() && s.chars().all(char::is_alphanumeric),
            ))
        },
        "isspace" => |_, s, _| {
            Ok(Value::Bool(
                !s.is_empty() && s.chars().all(char::is_whitespace),
            ))
        },
        "isupper" => |_, s, _| {
            Ok(Value::Bool(
                s.chars().any(char::is_uppercase) && !s.chars().any(char::is_lowercase),
            ))
        },
        "islower" => |_, s, _| {
            Ok(Value::Bool(
                s.chars().any(char::is_lowercase) && !s.chars().any(char::is_uppercase),
            ))
        },
        "isidentifier" => |_, s, _| Ok(Value::Bool(crate::library::helpers::identifier(s))),
        "zfill" => zfill,
        "ljust" => |i, s, a| justify(i, s, a, 0),
        "rjust" => |i, s, a| justify(i, s, a, 1),
        "center" => |i, s, a| justify(i, s, a, 2),
        "removeprefix" => |i, s, a| {
            let p = arg(i, &a, 0, "prefix")?;
            let p = text(i, &p)?;
            Ok(Value::str(s.strip_prefix(&*p).unwrap_or(s)))
        },
        "removesuffix" => |i, s, a| {
            let p = arg(i, &a, 0, "suffix")?;
            let p = text(i, &p)?;
            Ok(Value::str(s.strip_suffix(&*p).unwrap_or(s)))
        },
        "expandtabs" => |i, s, a| {
            let size = match opt(&a, 0, "tabsize") {
                Some(n) => integer(i, &n)?.max(0) as usize,
                None => 8,
            };
            Ok(Value::str(expand_tabs(s, size)))
        },
        "encode" => crate::library::bytes_methods::encode,
        _ => return None,
    };
    Some(method(name, &receiver, move |i, r, a| {
        let Value::Str(s) = r else { unreachable!() };
        body(i, s, a)
    }))
}

fn join(i: &mut Interpreter, s: &str, a: Arguments) -> Outcome {
    let items = arg(i, &a, 0, "iterable")?;
    let mut out = String::new();
    for (n, item) in i.elements(&items)?.iter().enumerate() {
        if n > 0 {
            out.push_str(s);
        }
        match item {
            Value::Str(part) => out.push_str(part),
            Value::Object(_) if matches!(i.host().unwrap(item), Some(Value::Str(_))) => {
                out.push_str(&crate::library::helpers::text(i, item)?);
            }
            other => {
                let class = crate::library::sys_module::class_name(i, other);
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("sequence item {n}: expected str instance, {class} found"),
                ));
            }
        }
    }
    Ok(Value::str(out))
}

fn split(i: &mut Interpreter, s: &str, a: Arguments, from_right: bool) -> Outcome {
    let separator = match opt(&a, 0, "sep") {
        Some(v) => Some(text(i, &v)?),
        None => None,
    };
    let limit = match opt(&a, 1, "maxsplit") {
        Some(v) => integer(i, &v)?,
        None => -1,
    };
    let limit = usize::try_from(limit).ok();
    let mut parts: Vec<String> = match &separator {
        Some(sep) if sep.is_empty() => {
            return Err(fail(i, ErrorKind::Value, "empty separator"));
        }
        Some(sep) => match (limit, from_right) {
            (None, _) => s.split(&**sep).map(String::from).collect(),
            (Some(n), false) => s.splitn(n + 1, &**sep).map(String::from).collect(),
            (Some(n), true) => {
                let mut p: Vec<String> = s.rsplitn(n + 1, &**sep).map(String::from).collect();
                p.reverse();
                p
            }
        },
        None => split_whitespace(s, limit, from_right),
    };
    if separator.is_none() {
        parts.retain(|p| !p.is_empty());
    }
    Ok(Value::list(parts.into_iter().map(Value::str).collect()))
}

/// Splitting on runs of whitespace, at most `limit` times, from either end;
/// the unsplit rest keeps its inner whitespace.
fn split_whitespace(s: &str, limit: Option<usize>, from_right: bool) -> Vec<String> {
    let Some(limit) = limit else {
        return s.split_whitespace().map(String::from).collect();
    };
    if from_right {
        let reversed: String = s.chars().rev().collect();
        let mut parts = split_whitespace(&reversed, Some(limit), false);
        parts.reverse();
        return parts
            .into_iter()
            .map(|p| p.chars().rev().collect())
            .collect();
    }
    let mut parts = vec![];
    let mut rest = s.trim_start();
    while !rest.is_empty() {
        if parts.len() == limit {
            parts.push(rest.to_string());
            break;
        }
        match rest.find(char::is_whitespace) {
            Some(end) => {
                parts.push(rest[..end].to_string());
                rest = rest[end..].trim_start();
            }
            None => {
                parts.push(rest.to_string());
                break;
            }
        }
    }
    parts
}

fn splitlines(i: &mut Interpreter, s: &str, a: Arguments) -> Outcome {
    let keep = opt(&a, 0, "keepends").is_some_and(|v| v.truthy());
    let _ = i;
    let mut out = vec![];
    let mut start = 0;
    let bytes = s.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let end = match bytes[at] {
            b'\r' if bytes.get(at + 1) == Some(&b'\n') => Some(at + 2),
            b'\n' | b'\r' | 0x0b | 0x0c => Some(at + 1),
            _ => None,
        };
        match end {
            Some(end) => {
                out.push(Value::str(&s[start..if keep { end } else { at }]));
                start = end;
                at = end;
            }
            None => at += 1,
        }
    }
    if start < s.len() {
        out.push(Value::str(&s[start..]));
    }
    Ok(Value::list(out))
}

fn strip(i: &mut Interpreter, s: &str, a: Arguments, left: bool, right: bool) -> Outcome {
    let chars: Option<Vec<char>> = match opt(&a, 0, "chars") {
        Some(v) => Some(text(i, &v)?.chars().collect()),
        None => None,
    };
    let matches = |c: char| match &chars {
        Some(set) => set.contains(&c),
        None => c.is_whitespace(),
    };
    let mut out = s;
    if left {
        out = out.trim_start_matches(matches);
    }
    if right {
        out = out.trim_end_matches(matches);
    }
    Ok(Value::str(out))
}

/// The bytes of `s` between the places `bounds` give: none when it is
/// from after where it is to, where not even nothing is found. With no
/// bounds it is all of it, and its characters need no counting.
fn within(i: &mut Interpreter, s: &Rc<str>, bounds: [Option<i128>; 2]) -> Option<Range<usize>> {
    if bounds == [None, None] {
        return Some(0..s.len());
    }
    let index = i.text_index(s);
    affix_places(bounds, index.len()).map(|places| index.byte(places.start)..index.byte(places.end))
}

fn affix(i: &mut Interpreter, s: &Rc<str>, a: Arguments, prefix: bool) -> Outcome {
    let name = if prefix { "startswith" } else { "endswith" };
    let (wanted, bounds) = affix_arguments(i, "str", name, &a)?;
    let within = within(i, s, bounds).map(|bytes| &s[bytes]);
    let candidates = match &wanted {
        Value::Tuple(t) => t.to_vec(),
        other => vec![other.clone()],
    };
    // Each is tried as it is reached: what comes after one that matches
    // is not looked at, so it is not refused.
    for c in candidates {
        let Ok(c) = text(i, &c) else {
            let class = crate::library::sys_module::class_name(i, &c);
            let message = match &wanted {
                Value::Tuple(_) => format!("tuple for {name} must only contain str, not {class}"),
                _ => format!("{name} first arg must be str or a tuple of str, not {class}"),
            };
            return Err(fail(i, ErrorKind::Type, message));
        };
        if within.is_some_and(|within| {
            if prefix {
                within.starts_with(&*c)
            } else {
                within.ends_with(&*c)
            }
        }) {
            return Ok(Value::Bool(true));
        }
    }
    Ok(Value::Bool(false))
}

/// What `startswith` or `endswith` (`name`) of `class` is given, as
/// CPython takes it: by position only, what to look for and then where
/// to look from and to, each `None` or a whole number. Where to look is
/// read before anything is looked for, so it is refused even when
/// nothing is.
pub(crate) fn affix_arguments(
    i: &mut Interpreter,
    class: &str,
    name: &str,
    a: &Arguments,
) -> Result<(Value, [Option<i128>; 2]), Exception> {
    if !a.keywords.is_empty() {
        let message = format!("{class}.{name}() takes no keyword arguments");
        return Err(fail(i, ErrorKind::Type, message));
    }
    let (wanted, bounds) = match a.positional.as_slice() {
        [] => {
            let message = format!("{name} expected at least 1 argument, got 0");
            return Err(fail(i, ErrorKind::Type, message));
        }
        [wanted, bounds @ ..] if bounds.len() <= 2 => (wanted, bounds),
        given => {
            let message = format!("{name} expected at most 3 arguments, got {}", given.len());
            return Err(fail(i, ErrorKind::Type, message));
        }
    };
    let mut read = [None; 2];
    for (at, given) in bounds.iter().enumerate() {
        read[at] = slice_bound(i, given)?;
    }
    Ok((wanted.clone(), read))
}

/// The places of something `length` long that `startswith` and
/// `endswith` look in, given from where and to where: none when it is
/// from after where it is to, where not even nothing is found.
pub(crate) fn affix_places(
    [start, end]: [Option<i128>; 2],
    length: usize,
) -> Option<std::ops::Range<usize>> {
    let length = length as i128;
    // A place counted from the end, and never before the start. Only
    // the end is brought within the length: a start past it finds
    // nothing.
    let placed = |n: i128| if n < 0 { (n + length).max(0) } else { n };
    let start = start.map_or(0, placed);
    let end = end.map_or(length, |n| placed(n).min(length));
    (start <= end).then_some(start as usize..end as usize)
}

fn replace(i: &mut Interpreter, s: &str, a: Arguments) -> Outcome {
    let old = arg(i, &a, 0, "old")?;
    let old = text(i, &old)?;
    let new = arg(i, &a, 1, "new")?;
    let new = text(i, &new)?;
    let count = match opt(&a, 2, "count") {
        Some(v) => usize::try_from(integer(i, &v)?).ok(),
        None => None,
    };
    Ok(Value::str(match count {
        Some(n) => s.replacen(&*old, &new, n),
        None => s.replace(&*old, &new),
    }))
}

/// What `find`, `count` or one of their kin (`name`) is given, as
/// CPython takes it: what to look for, and the bytes of `s` to look in
/// (see [`within`]).
fn sought(
    i: &mut Interpreter,
    s: &Rc<str>,
    name: &str,
    a: &Arguments,
) -> Result<(Rc<str>, Option<Range<usize>>), Exception> {
    let (wanted, bounds) = affix_arguments(i, "str", name, a)?;
    let Ok(needle) = text(i, &wanted) else {
        let class = crate::library::sys_module::class_name(i, &wanted);
        let message = format!("{name}() argument 1 must be str, not {class}");
        return Err(fail(i, ErrorKind::Type, message));
    };
    Ok((needle, within(i, s, bounds)))
}

fn find(i: &mut Interpreter, s: &Rc<str>, a: Arguments, from_right: bool, raise: bool) -> Outcome {
    let name = match (from_right, raise) {
        (false, false) => "find",
        (true, false) => "rfind",
        (false, true) => "index",
        (true, true) => "rindex",
    };
    let (needle, places) = sought(i, s, name, &a)?;
    let found = places.and_then(|places| {
        let within = &s[places.clone()];
        let at = if from_right {
            within.rfind(&*needle)
        } else {
            within.find(&*needle)
        };
        at.map(|at| places.start + at)
    });
    match found {
        Some(byte) => Ok(Value::Int(i.text_index(s).place(byte) as i128)),
        None if raise => Err(fail(i, ErrorKind::Value, "substring not found")),
        None => Ok(Value::Int(-1)),
    }
}

fn count(i: &mut Interpreter, s: &Rc<str>, a: Arguments) -> Outcome {
    let (needle, places) = sought(i, s, "count", &a)?;
    let Some(places) = places else {
        return Ok(Value::Int(0));
    };
    Ok(Value::Int(if needle.is_empty() {
        // Between each two characters, and at both ends.
        let index = i.text_index(s);
        (index.place(places.end) - index.place(places.start)) as i128 + 1
    } else {
        s[places].matches(&*needle).count() as i128
    }))
}

fn partition(i: &mut Interpreter, s: &str, a: Arguments, from_right: bool) -> Outcome {
    let sep = arg(i, &a, 0, "sep")?;
    let sep = text(i, &sep)?;
    if sep.is_empty() {
        return Err(fail(i, ErrorKind::Value, "empty separator"));
    }
    let found = if from_right {
        s.rfind(&*sep)
    } else {
        s.find(&*sep)
    };
    let parts = match found {
        Some(at) => [&s[..at], &*sep, &s[at + sep.len()..]],
        None if from_right => ["", "", s],
        None => [s, "", ""],
    };
    Ok(Value::tuple(parts.iter().map(Value::str).collect()))
}

/// `s.translate(table)`: each character mapped through `table` by its
/// code: to another code, a string, or nothing; kept when not there.
fn translate(i: &mut Interpreter, s: &str, a: Arguments) -> Outcome {
    let table = arg(i, &a, 0, "table")?;
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match i.index(&table, &Value::Int(i128::from(u32::from(c)))) {
            Ok(Value::None) => {}
            Ok(Value::Int(n)) => match u32::try_from(n).ok().and_then(char::from_u32) {
                Some(mapped) => out.push(mapped),
                None => {
                    return Err(fail(
                        i,
                        ErrorKind::Value,
                        "character mapping must be in range(0x110000)",
                    ));
                }
            },
            Ok(Value::Str(mapped)) => out.push_str(&mapped),
            Ok(other) => {
                let mapped = text(i, &other)?;
                out.push_str(&mapped);
            }
            Err(e)
                if matches!(e.kind, Some(ErrorKind::Key | ErrorKind::Index))
                    || crate::library::exceptions::is_lookup_error(i, &e.value) =>
            {
                out.push(c)
            }
            Err(e) => return Err(e),
        }
    }
    Ok(Value::str(out))
}

/// `str.maketrans(x, y=None, z=None)`: a table for `translate`.
pub(crate) fn maketrans(i: &mut Interpreter, a: Arguments) -> Outcome {
    let x = arg(i, &a, 0, "x")?;
    let mut table = uast_eval::Map::data();
    let code = |c: char| Value::Int(i128::from(u32::from(c)));
    match a.positional.get(1) {
        None => {
            let Value::Map(given) = &x else {
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    "if you give only one argument to maketrans it must be a dict",
                ));
            };
            for (k, v) in given.borrow().iter() {
                let key = match k {
                    Value::Str(k) if k.chars().count() == 1 => {
                        code(k.chars().next().unwrap_or('\0'))
                    }
                    Value::Int(_) => k.clone(),
                    _ => {
                        return Err(fail(
                            i,
                            ErrorKind::Value,
                            "string keys in translate table must be of length 1",
                        ));
                    }
                };
                table.insert(key, v.clone()).ok();
            }
        }
        Some(y) => {
            let (x, y) = (text(i, &x)?, text(i, y)?);
            if x.chars().count() != y.chars().count() {
                return Err(fail(
                    i,
                    ErrorKind::Value,
                    "the first two maketrans arguments must have equal length",
                ));
            }
            for (from, to) in x.chars().zip(y.chars()) {
                table.insert(code(from), code(to)).ok();
            }
            if let Some(z) = a.positional.get(2) {
                for c in text(i, z)?.chars() {
                    table.insert(code(c), Value::None).ok();
                }
            }
        }
    }
    Ok(Value::map(table))
}

fn title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut previous_cased = false;
    for c in s.chars() {
        if previous_cased {
            out.extend(c.to_lowercase());
        } else {
            out.extend(c.to_uppercase());
        }
        previous_cased = c.is_alphabetic();
    }
    out
}

fn zfill(i: &mut Interpreter, s: &str, a: Arguments) -> Outcome {
    let width = arg(i, &a, 0, "width")?;
    let width = integer(i, &width)?.max(0) as usize;
    let length = s.chars().count();
    if length >= width {
        return Ok(Value::str(s));
    }
    let (sign, digits) = match s.chars().next() {
        Some(c @ ('+' | '-')) => (c.to_string(), &s[1..]),
        _ => (String::new(), s),
    };
    Ok(Value::str(format!(
        "{sign}{}{digits}",
        "0".repeat(width - length)
    )))
}

/// Pads to a width: on the right (0), the left (1) or both (2).
fn justify(i: &mut Interpreter, s: &str, a: Arguments, side: u8) -> Outcome {
    let width = arg(i, &a, 0, "width")?;
    let width = integer(i, &width)?.max(0) as usize;
    let fill = match opt(&a, 1, "fillchar") {
        Some(v) => {
            let f = text(i, &v)?;
            let mut chars = f.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => c,
                _ => {
                    return Err(fail(
                        i,
                        ErrorKind::Type,
                        "the fill character must be exactly one character long",
                    ));
                }
            }
        }
        None => ' ',
    };
    let length = s.chars().count();
    if length >= width {
        return Ok(Value::str(s));
    }
    let pad = width - length;
    let (left, right) = match side {
        0 => (0, pad),
        1 => (pad, 0),
        // As CPython: the odd character goes left when the width is odd.
        _ => {
            let left = pad / 2 + (pad & width & 1);
            (left, pad - left)
        }
    };
    let f = fill.to_string();
    Ok(Value::str(format!(
        "{}{s}{}",
        f.repeat(left),
        f.repeat(right)
    )))
}

fn expand_tabs(s: &str, size: usize) -> String {
    let mut out = String::with_capacity(s.len());
    let mut column = 0;
    for c in s.chars() {
        match c {
            '\t' => {
                if size > 0 {
                    let n = size - column % size;
                    out.extend(std::iter::repeat_n(' ', n));
                    column += n;
                }
            }
            '\n' | '\r' => {
                out.push(c);
                column = 0;
            }
            _ => {
                out.push(c);
                column += 1;
            }
        }
    }
    out
}
