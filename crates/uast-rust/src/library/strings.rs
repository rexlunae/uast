//! `str`, `String` and `char` methods. A character is a string of one
//! character.

use crate::intrinsic_keyword::IntrinsicKeyword;
use crate::library::helpers::*;
use crate::library::iterators::iter_of;
use crate::library::values::*;
use uast_eval::{Arguments, Interpreter, Value};

/// What a string method looks for: a string, a character, characters or a
/// predicate on characters.
enum Pattern {
    Text(String),
    Chars(Vec<char>),
    Predicate(Value),
}

fn pattern(v: &Value) -> Pattern {
    let v = deref(v);
    if let Some(t) = text(&v) {
        return Pattern::Text(t);
    }
    match &v {
        Value::List(l) => Pattern::Chars(
            l.borrow()
                .iter()
                .filter_map(text)
                .filter_map(|s| s.chars().next())
                .collect(),
        ),
        Value::Tuple(t) => Pattern::Chars(
            t.iter()
                .filter_map(text)
                .filter_map(|s| s.chars().next())
                .collect(),
        ),
        _ => Pattern::Predicate(v),
    }
}

/// The byte ranges in `s` where `p` matches, from the start.
fn matches(
    i: &mut Interpreter,
    s: &str,
    p: &Pattern,
) -> Result<Vec<(usize, usize)>, uast_eval::Exception> {
    let mut out = vec![];
    match p {
        Pattern::Text(t) => {
            if t.is_empty() {
                let mut at: Vec<usize> = s.char_indices().map(|(i, _)| i).collect();
                at.push(s.len());
                return Ok(at.into_iter().map(|a| (a, a)).collect());
            }
            let mut from = 0;
            while let Some(at) = s[from..].find(t.as_str()) {
                out.push((from + at, from + at + t.len()));
                from += at + t.len();
            }
        }
        Pattern::Chars(cs) => {
            for (at, c) in s.char_indices() {
                if cs.contains(&c) {
                    out.push((at, at + c.len_utf8()));
                }
            }
        }
        Pattern::Predicate(f) => {
            for (at, c) in s.char_indices() {
                let r = i.call(f, Arguments::new(vec![Value::str(c.to_string())]))?;
                if r.truthy() {
                    out.push((at, at + c.len_utf8()));
                }
            }
        }
    }
    Ok(out)
}

fn char_matches(i: &mut Interpreter, c: char, p: &Pattern) -> Result<bool, uast_eval::Exception> {
    Ok(match p {
        Pattern::Text(t) => t.chars().count() == 1 && t.starts_with(c),
        Pattern::Chars(cs) => cs.contains(&c),
        Pattern::Predicate(f) => i
            .call(f, Arguments::new(vec![Value::str(c.to_string())]))?
            .truthy(),
    })
}

fn pieces(i: &mut Interpreter, pieces: Vec<&str>) -> Value {
    let items = pieces.into_iter().map(Value::str).collect();
    iter_of(i, items)
}

fn char_of(s: &str) -> Option<char> {
    let mut chars = s.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

/// Calls the string method `name` of `receiver`.
pub(crate) fn method(i: &mut Interpreter, receiver: &Value, name: &str, a: Arguments) -> Outcome {
    let s = text(receiver).unwrap_or_default();
    let p = |n: usize| pattern(&arg(&a, n));
    let owned = || {
        receiver.opaque::<RustString>().is_some()
            || deref(receiver).opaque::<RustString>().is_some()
    };
    let target = deref(receiver);
    let buffer = target.opaque::<RustString>();
    Ok(match name {
        // A `String` changed in place.
        "push_str" | "push" => {
            let added = text(&arg(&a, 0)).unwrap_or_default();
            match buffer {
                Some(b) => b.0.borrow_mut().push_str(&added),
                None => return Err(wrong(i, format!("{name} on a string that cannot change"))),
            }
            Value::None
        }
        "pop" => {
            let popped = buffer.and_then(|b| b.0.borrow_mut().pop());
            option(i, popped.map(|c| Value::str(c.to_string())))
        }
        "clear" => {
            if let Some(b) = buffer {
                b.0.borrow_mut().clear();
            }
            Value::None
        }
        "truncate" => {
            let at = int_of(&arg(&a, 0)).unwrap_or(0) as usize;
            if let Some(b) = buffer {
                b.0.borrow_mut().truncate(at);
            }
            Value::None
        }
        "insert" | "insert_str" => {
            let at = int_of(&arg(&a, 0)).unwrap_or(0) as usize;
            let added = text(&arg(&a, 1)).unwrap_or_default();
            if let Some(b) = buffer {
                b.0.borrow_mut().insert_str(at, &added);
            }
            Value::None
        }
        "remove" => {
            let at = int_of(&arg(&a, 0)).unwrap_or(0) as usize;
            let removed = buffer.map(|b| b.0.borrow_mut().remove(at));
            Value::str(removed.map(|c| c.to_string()).unwrap_or_default())
        }
        "retain" => {
            let f = arg(&a, 0);
            let mut kept = String::new();
            for c in s.chars() {
                if i.call(&f, Arguments::new(vec![Value::str(c.to_string())]))?
                    .truthy()
                {
                    kept.push(c);
                }
            }
            if let Some(b) = buffer {
                *b.0.borrow_mut() = kept;
            }
            Value::None
        }
        "extend" => {
            let items = crate::library::iterators::collect_all(i, &arg(&a, 0))?;
            if let Some(b) = buffer {
                for x in items {
                    b.0.borrow_mut().push_str(&text(&x).unwrap_or_default());
                }
            }
            Value::None
        }
        "write_str" | "write_fmt" => {
            let added = text(&arg(&a, 0)).unwrap_or_default();
            if let Some(b) = buffer {
                b.0.borrow_mut().push_str(&added);
            }
            ok(i, Value::None)
        }
        "write_char" => {
            let added = text(&arg(&a, 0)).unwrap_or_default();
            if let Some(b) = buffer {
                b.0.borrow_mut().push_str(&added);
            }
            ok(i, Value::None)
        }
        "reserve" | "shrink_to_fit" | "reserve_exact" => Value::None,
        "capacity" => Value::Int(s.len() as i128),
        "len" => Value::Int(s.len() as i128),
        "is_empty" => Value::Bool(s.is_empty()),
        "to_string" | "to_owned" | "into" | "clone" | "into_string" | "to_os_string"
        | "into_owned" | "into_boxed_str" | "to_path_buf" => {
            if let Some(w) = wanted(&a)
                && w.contains("PathBuf")
            {
                return Ok(path_value(s));
            }
            string(s)
        }
        "as_str" | "as_ref" | "borrow" | "as_os_str" | "deref" | "trim_matches_none"
        | "as_mut_str" => {
            if owned() {
                Value::str(s)
            } else {
                target.clone()
            }
        }
        "to_str" => some(i, Value::str(s)),
        "to_string_lossy" => Value::str(s),
        "as_bytes" | "bytes_vec" | "as_encoded_bytes" => Value::bytes(s.as_bytes()),
        "into_bytes" | "to_vec" => byte_list(s.as_bytes()),
        "bytes" => {
            let items = s.bytes().map(|b| Value::Int(b as i128)).collect();
            iter_of(i, items)
        }
        "chars" => {
            let items = s.chars().map(|c| Value::str(c.to_string())).collect();
            iter_of(i, items)
        }
        "char_indices" => {
            let items = s
                .char_indices()
                .map(|(at, c)| {
                    Value::tuple(vec![Value::Int(at as i128), Value::str(c.to_string())])
                })
                .collect();
            iter_of(i, items)
        }
        "lines" => pieces(i, s.lines().collect()),
        "split_whitespace" | "split_ascii_whitespace" => pieces(i, s.split_whitespace().collect()),
        "split" | "split_terminator" | "split_inclusive" => {
            let found = matches(i, &s, &p(0))?;
            let mut out = vec![];
            let mut from = 0;
            for (start, end) in found {
                if name == "split"
                    && start == end
                    && (start == 0 || start == s.len())
                    && !s.is_empty()
                {
                    // An empty pattern splits around every character, with
                    // an empty piece at each end.
                }
                if name == "split_inclusive" {
                    out.push(&s[from..end]);
                } else {
                    out.push(&s[from..start]);
                }
                from = end;
            }
            if name == "split" || from < s.len() {
                out.push(&s[from..]);
            }
            if name == "split_terminator" && out.last() == Some(&"") {
                out.pop();
            }
            pieces(i, out)
        }
        "rsplit" | "rsplit_terminator" => {
            let found = matches(i, &s, &p(0))?;
            let mut out = vec![];
            let mut from = 0;
            for (start, end) in found {
                out.push(&s[from..start]);
                from = end;
            }
            out.push(&s[from..]);
            if name == "rsplit_terminator" && out.last() == Some(&"") {
                out.pop();
            }
            out.reverse();
            pieces(i, out)
        }
        "splitn" | "rsplitn" => {
            let n = int_of(&arg(&a, 0)).unwrap_or(0) as usize;
            let found = matches(i, &s, &p(1))?;
            let mut out = vec![];
            if n > 0 {
                if name == "splitn" {
                    let mut from = 0;
                    for (start, end) in found.into_iter().take(n - 1) {
                        out.push(&s[from..start]);
                        from = end;
                    }
                    out.push(&s[from..]);
                } else {
                    let mut to = s.len();
                    for (start, end) in found.into_iter().rev().take(n - 1) {
                        out.push(&s[end..to]);
                        to = start;
                    }
                    out.push(&s[..to]);
                }
            }
            pieces(i, out)
        }
        "split_once" | "rsplit_once" => {
            let found = matches(i, &s, &p(0))?;
            let hit = if name == "split_once" {
                found.first()
            } else {
                found.last()
            };
            match hit {
                Some(&(start, end)) => {
                    let pair = Value::tuple(vec![Value::str(&s[..start]), Value::str(&s[end..])]);
                    some(i, pair)
                }
                None => nothing(i),
            }
        }
        "split_at" => {
            let at = int_of(&arg(&a, 0)).unwrap_or(0) as usize;
            if !s.is_char_boundary(at) || at > s.len() {
                return Err(panic(format!("byte index {at} is not a char boundary")));
            }
            Value::tuple(vec![Value::str(&s[..at]), Value::str(&s[at..])])
        }
        "matches" => {
            let found = matches(i, &s, &p(0))?;
            let items = found
                .into_iter()
                .map(|(a, b)| Value::str(&s[a..b]))
                .collect();
            iter_of(i, items)
        }
        "match_indices" => {
            let found = matches(i, &s, &p(0))?;
            let items = found
                .into_iter()
                .map(|(a, b)| Value::tuple(vec![Value::Int(a as i128), Value::str(&s[a..b])]))
                .collect();
            iter_of(i, items)
        }
        "trim" => Value::str(s.trim()),
        "trim_start" | "trim_left" => Value::str(s.trim_start()),
        "trim_end" | "trim_right" => Value::str(s.trim_end()),
        "trim_matches" | "trim_start_matches" | "trim_end_matches" | "trim_left_matches"
        | "trim_right_matches" => {
            let pat = p(0);
            let mut start = 0;
            let mut end = s.len();
            let front = !name.contains("end") && !name.contains("right");
            let back = !name.contains("start") && !name.contains("left");
            if let Pattern::Text(t) = &pat
                && char_of(t).is_none()
            {
                if t.is_empty() {
                    return Ok(Value::str(&s));
                }
                if front {
                    while s[start..end].starts_with(t.as_str()) {
                        start += t.len();
                    }
                }
                if back {
                    while s[start..end].ends_with(t.as_str()) {
                        end -= t.len();
                    }
                }
            } else {
                if front {
                    for (at, c) in s.char_indices() {
                        if char_matches(i, c, &pat)? {
                            start = at + c.len_utf8();
                        } else {
                            break;
                        }
                    }
                }
                if back {
                    for (at, c) in s[start..].char_indices().rev() {
                        if char_matches(i, c, &pat)? {
                            end = start + at;
                        } else {
                            break;
                        }
                    }
                }
            }
            Value::str(&s[start..end.max(start)])
        }
        "starts_with" | "ends_with" => {
            let pat = p(0);
            let hit = match &pat {
                Pattern::Text(t) => {
                    if name == "starts_with" {
                        s.starts_with(t.as_str())
                    } else {
                        s.ends_with(t.as_str())
                    }
                }
                _ => {
                    let c = if name == "starts_with" {
                        s.chars().next()
                    } else {
                        s.chars().next_back()
                    };
                    match c {
                        Some(c) => char_matches(i, c, &pat)?,
                        None => false,
                    }
                }
            };
            Value::Bool(hit)
        }
        "strip_prefix" | "strip_suffix" => {
            let pat = p(0);
            let rest = match &pat {
                Pattern::Text(t) => {
                    if name == "strip_prefix" {
                        s.strip_prefix(t.as_str())
                    } else {
                        s.strip_suffix(t.as_str())
                    }
                }
                _ => {
                    let c = if name == "strip_prefix" {
                        s.chars().next()
                    } else {
                        s.chars().next_back()
                    };
                    match c {
                        Some(c) if char_matches(i, c, &pat)? => Some(if name == "strip_prefix" {
                            &s[c.len_utf8()..]
                        } else {
                            &s[..s.len() - c.len_utf8()]
                        }),
                        _ => None,
                    }
                }
            };
            option(i, rest.map(Value::str))
        }
        "contains" => {
            let found = matches(i, &s, &p(0))?;
            Value::Bool(!found.is_empty())
        }
        "find" | "rfind" => {
            let found = matches(i, &s, &p(0))?;
            let hit = if name == "find" {
                found.first()
            } else {
                found.last()
            };
            option(i, hit.map(|(a, _)| Value::Int(*a as i128)))
        }
        "replace" | "replacen" => {
            let found = matches(i, &s, &p(0))?;
            let with = text(&arg(&a, 1)).unwrap_or_default();
            let limit = if name == "replacen" {
                int_of(&arg(&a, 2)).unwrap_or(0) as usize
            } else {
                usize::MAX
            };
            let mut out = String::new();
            let mut from = 0;
            for (start, end) in found.into_iter().take(limit) {
                out.push_str(&s[from..start]);
                out.push_str(&with);
                from = end;
            }
            out.push_str(&s[from..]);
            string(out)
        }
        "repeat" => string(s.repeat(int_of(&arg(&a, 0)).unwrap_or(0) as usize)),
        "to_lowercase" => string(s.to_lowercase()),
        "to_uppercase" => string(s.to_uppercase()),
        "to_ascii_lowercase" => string(s.to_ascii_lowercase()),
        "to_ascii_uppercase" => string(s.to_ascii_uppercase()),
        "make_ascii_lowercase" | "make_ascii_uppercase" => {
            if let Some(b) = buffer {
                let changed = if name.ends_with("lowercase") {
                    s.to_ascii_lowercase()
                } else {
                    s.to_ascii_uppercase()
                };
                *b.0.borrow_mut() = changed;
            }
            Value::None
        }
        "eq_ignore_ascii_case" => {
            Value::Bool(s.eq_ignore_ascii_case(&text(&arg(&a, 0)).unwrap_or_default()))
        }
        "is_ascii" => Value::Bool(s.is_ascii()),
        "is_char_boundary" => {
            Value::Bool(s.is_char_boundary(int_of(&arg(&a, 0)).unwrap_or(0) as usize))
        }
        "get" => {
            let range = arg(&a, 0);
            match crate::library::collections::byte_range(&range, s.len()) {
                Some((x, y))
                    if x <= y && y <= s.len() && s.is_char_boundary(x) && s.is_char_boundary(y) =>
                {
                    some(i, Value::str(&s[x..y]))
                }
                _ => nothing(i),
            }
        }
        "parse" => {
            let named = a.keyword(IntrinsicKeyword::Named.as_str()).and_then(text);
            let class = a
                .keyword(IntrinsicKeyword::Class.as_str())
                .zip(named.as_deref());
            crate::library::numbers::parse(i, &s, wanted(&a).as_deref(), class)?
        }
        "cmp" | "partial_cmp" => {
            let o = crate::library::compare::compare(i, receiver, &arg(&a, 0))?;
            let v = crate::library::compare::ordering_value(i, o);
            if name == "partial_cmp" { some(i, v) } else { v }
        }
        "encode_utf16" => {
            let items = s.encode_utf16().map(|u| Value::Int(u as i128)).collect();
            iter_of(i, items)
        }
        "escape_default" | "escape_debug" => string(if name == "escape_default" {
            s.escape_default().to_string()
        } else {
            s.escape_debug().to_string()
        }),
        "display" => Value::str(s),
        // A character's methods.
        _ if char_of(&s).is_some() => {
            let c = char_of(&s).unwrap_or_default();
            char_method(i, c, name, &a)?
        }
        _ => return Err(wrong(i, format!("a string has no method {name}"))),
    })
}

fn char_method(i: &mut Interpreter, c: char, name: &str, a: &Arguments) -> Outcome {
    Ok(match name {
        "is_alphabetic" => Value::Bool(c.is_alphabetic()),
        "is_alphanumeric" => Value::Bool(c.is_alphanumeric()),
        "is_numeric" => Value::Bool(c.is_numeric()),
        "is_whitespace" => Value::Bool(c.is_whitespace()),
        "is_uppercase" => Value::Bool(c.is_uppercase()),
        "is_lowercase" => Value::Bool(c.is_lowercase()),
        "is_control" => Value::Bool(c.is_control()),
        "is_ascii_digit" => Value::Bool(c.is_ascii_digit()),
        "is_ascii_hexdigit" => Value::Bool(c.is_ascii_hexdigit()),
        "is_ascii_alphabetic" => Value::Bool(c.is_ascii_alphabetic()),
        "is_ascii_alphanumeric" => Value::Bool(c.is_ascii_alphanumeric()),
        "is_ascii_uppercase" => Value::Bool(c.is_ascii_uppercase()),
        "is_ascii_lowercase" => Value::Bool(c.is_ascii_lowercase()),
        "is_ascii_whitespace" => Value::Bool(c.is_ascii_whitespace()),
        "is_ascii_punctuation" => Value::Bool(c.is_ascii_punctuation()),
        "is_ascii_graphic" => Value::Bool(c.is_ascii_graphic()),
        "is_ascii_control" => Value::Bool(c.is_ascii_control()),
        "is_digit" => Value::Bool(c.is_digit(int_of(&arg(a, 0)).unwrap_or(10) as u32)),
        "to_digit" => {
            let d = c.to_digit(int_of(&arg(a, 0)).unwrap_or(10) as u32);
            option(i, d.map(|d| Value::Int(d as i128)))
        }
        "len_utf8" => Value::Int(c.len_utf8() as i128),
        "len_utf16" => Value::Int(c.len_utf16() as i128),
        "to_ascii_uppercase" => Value::str(c.to_ascii_uppercase().to_string()),
        "to_ascii_lowercase" => Value::str(c.to_ascii_lowercase().to_string()),
        "escape_unicode" => string(c.escape_unicode().to_string()),
        _ => return Err(wrong(i, format!("a char has no method {name}"))),
    })
}
