use super::values::{index_of, to_string};
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{ErrorKind, Native, Value, equal};

/// The members of a JavaScript array that do not run a callback.
pub(crate) fn member(list: &Rc<RefCell<Vec<Value>>>, name: &str) -> Option<Value> {
    let held = Value::List(list.clone());
    match name {
        "push" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "push requires a list"));
            };
            list.borrow_mut().extend(a.positional);
            Ok(Value::Int(list.borrow().len() as i128))
        })),
        "pop" => Some(Native::holding(name, held, |i, receiver, _| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "pop requires a list"));
            };
            Ok(list.borrow_mut().pop().unwrap_or(Value::None))
        })),
        "shift" => Some(Native::holding(name, held, |i, receiver, _| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "shift requires a list"));
            };
            let mut list = list.borrow_mut();
            if list.is_empty() {
                Ok(Value::None)
            } else {
                Ok(list.remove(0))
            }
        })),
        "unshift" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "unshift requires a list"));
            };
            let mut list = list.borrow_mut();
            for (at, value) in a.positional.into_iter().enumerate() {
                list.insert(at, value);
            }
            Ok(Value::Int(list.len() as i128))
        })),
        "join" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "join requires a list"));
            };
            let separator = match a.positional.first() {
                Some(Value::None) | None => ",".to_string(),
                Some(separator) => to_string(separator),
            };
            let items: Vec<String> = list
                .borrow()
                .iter()
                .map(|element| {
                    if matches!(element, Value::None) {
                        String::new()
                    } else {
                        to_string(element)
                    }
                })
                .collect();
            Ok(Value::str(items.join(&separator)))
        })),
        "slice" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "slice requires a list"));
            };
            let list = list.borrow();
            let length = list.len() as i128;
            let bound = |given: Option<&Value>, default: i128| -> i128 {
                match given.and_then(|value| match value {
                    Value::Int(n) => Some(*n),
                    Value::Float(f) => Some(*f as i128),
                    _ => None,
                }) {
                    Some(n) if n < 0 => (length + n).max(0),
                    Some(n) => n.min(length),
                    None => default,
                }
            };
            let start = bound(a.positional.first(), 0) as usize;
            let stop = bound(a.positional.get(1), length) as usize;
            let slice = if start < stop {
                list[start..stop].to_vec()
            } else {
                vec![]
            };
            Ok(Value::list(slice))
        })),
        "at" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "at requires a list"));
            };
            let list = list.borrow();
            let at = a.positional.first().and_then(index_of).unwrap_or(0) as i128;
            let at = if at < 0 { at + list.len() as i128 } else { at };
            Ok(if at >= 0 && (at as usize) < list.len() {
                list[at as usize].clone()
            } else {
                Value::None
            })
        })),
        "includes" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "includes requires a list"));
            };
            let needle = a.positional.first().cloned().unwrap_or(Value::None);
            Ok(Value::Bool(
                list.borrow().iter().any(|element| equal(element, &needle)),
            ))
        })),
        "indexOf" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "indexOf requires a list"));
            };
            let needle = a.positional.first().cloned().unwrap_or(Value::None);
            let found = list
                .borrow()
                .iter()
                .position(|element| equal(element, &needle));
            Ok(Value::Int(found.map_or(-1, |at| at as i128)))
        })),
        "concat" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "concat requires a list"));
            };
            let mut out = list.borrow().clone();
            for other in a.positional {
                match other {
                    Value::List(other) => out.extend(other.borrow().iter().cloned()),
                    other => out.push(other),
                }
            }
            Ok(Value::list(out))
        })),
        "toString" => Some(Native::holding(name, held, |i, receiver, _| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "toString requires a list"));
            };
            let items: Vec<String> = list
                .borrow()
                .iter()
                .map(|element| match element {
                    Value::None => String::new(),
                    other => to_string(other),
                })
                .collect();
            Ok(Value::str(items.join(",")))
        })),
        _ => None,
    }
}
