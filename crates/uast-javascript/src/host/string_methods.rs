use super::values::to_string;
use std::rc::Rc;
use uast_eval::{ErrorKind, Native, Value};

/// The members of a JavaScript string.
pub(crate) fn member(text: &Rc<str>, name: &str) -> Option<Value> {
    let held = Value::Str(text.clone());
    match name {
        "toUpperCase" => Some(Native::holding(name, held, |_, receiver, _| {
            Ok(Value::str(to_string(receiver).to_uppercase()))
        })),
        "toLowerCase" => Some(Native::holding(name, held, |_, receiver, _| {
            Ok(Value::str(to_string(receiver).to_lowercase()))
        })),
        "trim" => Some(Native::holding(name, held, |_, receiver, _| {
            Ok(Value::str(to_string(receiver).trim()))
        })),
        "split" => Some(Native::holding(name, held, |_, receiver, a| {
            let text = to_string(receiver);
            let parts: Vec<Value> = match a.positional.first() {
                Some(separator) => text.split(&to_string(separator)).map(Value::str).collect(),
                None => vec![Value::str(text)],
            };
            Ok(Value::list(parts))
        })),
        "slice" | "substring" => {
            let slice_mode = name == "slice";
            Some(Native::holding(name, held, move |_, receiver, a| {
                let text = to_string(receiver);
                let chars: Vec<char> = text.chars().collect();
                let length = chars.len() as i128;
                let bound = |given: Option<&Value>, default: i128| -> i128 {
                    match given {
                        Some(Value::Int(n)) => {
                            if slice_mode && *n < 0 {
                                (length + *n).max(0)
                            } else {
                                (*n).clamp(0, length)
                            }
                        }
                        Some(Value::Float(f)) => {
                            let n = *f as i128;
                            if slice_mode && n < 0 {
                                (length + n).max(0)
                            } else {
                                n.clamp(0, length)
                            }
                        }
                        _ => default,
                    }
                };
                let start = bound(a.positional.first(), 0) as usize;
                let stop = bound(a.positional.get(1), length) as usize;
                let out: String = if start < stop {
                    chars[start..stop].iter().collect()
                } else {
                    String::new()
                };
                Ok(Value::str(out))
            }))
        }
        "charAt" => Some(Native::holding(name, held, |_, receiver, a| {
            let text = to_string(receiver);
            let at = match a.positional.first() {
                Some(Value::Int(n)) => *n as usize,
                Some(Value::Float(f)) => *f as usize,
                _ => 0,
            };
            Ok(Value::str(
                text.chars().nth(at).map(String::from).unwrap_or_default(),
            ))
        })),
        "includes" => Some(Native::holding(name, held, |_, receiver, a| {
            let needle = a.positional.first().map(to_string).unwrap_or_default();
            Ok(Value::Bool(to_string(receiver).contains(&needle)))
        })),
        "startsWith" => Some(Native::holding(name, held, |_, receiver, a| {
            let needle = a.positional.first().map(to_string).unwrap_or_default();
            Ok(Value::Bool(to_string(receiver).starts_with(&needle)))
        })),
        "endsWith" => Some(Native::holding(name, held, |_, receiver, a| {
            let needle = a.positional.first().map(to_string).unwrap_or_default();
            Ok(Value::Bool(to_string(receiver).ends_with(&needle)))
        })),
        "indexOf" => Some(Native::holding(name, held, |_, receiver, a| {
            let text = to_string(receiver);
            let needle = a.positional.first().map(to_string).unwrap_or_default();
            Ok(Value::Int(
                text.find(&needle)
                    .map(|at| text[..at].chars().count() as i128)
                    .unwrap_or(-1),
            ))
        })),
        "replace" => Some(Native::holding(name, held, |_, receiver, a| {
            let text = to_string(receiver);
            let from = a.positional.first().map(to_string).unwrap_or_default();
            let to = a.positional.get(1).map(to_string).unwrap_or_default();
            Ok(Value::str(text.replacen(&from, &to, 1)))
        })),
        "repeat" => Some(Native::holding(name, held, |i, receiver, a| {
            let count = a
                .positional
                .first()
                .and_then(|value| match value {
                    Value::Int(n) if *n >= 0 => Some(*n as usize),
                    Value::Float(f) if *f >= 0.0 => Some(*f as usize),
                    _ => None,
                })
                .ok_or_else(|| i.error(ErrorKind::Type, "repeat requires a count"))?;
            Ok(Value::str(to_string(receiver).repeat(count)))
        })),
        "toString" => Some(Native::holding(name, held, |_, receiver, _| {
            Ok(Value::str(to_string(receiver)))
        })),
        _ => None,
    }
}
