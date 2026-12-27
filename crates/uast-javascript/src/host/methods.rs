use super::collection_methods;
use super::js_map::JsMap;
use super::js_regex::JsRegex;
use super::js_set::JsSet;
use super::promise_methods;
use super::regex_methods;
use super::set_methods;
use super::values::{promise_of, rejected, to_string};
use uast_eval::{Native, Value};

/// The member of a value the host supplies: methods of strings, arrays,
/// numbers and host containers, and the static members of `Array` and
/// `Promise`.
pub(crate) fn member(value: &Value, name: &str) -> Option<Value> {
    match value {
        Value::Str(text) => {
            if name == "length" {
                return Some(Value::Int(text.chars().count() as i128));
            }
            super::string_methods::member(text, name)
        }
        Value::List(list) => {
            if name == "length" {
                return Some(Value::Int(list.borrow().len() as i128));
            }
            super::array_methods::member(list, name)
                .or_else(|| super::array_callback_methods::member(list, name))
        }
        Value::Int(_) | Value::Float(_) | Value::Bool(_) => number_member(value, name),
        Value::Opaque(opaque) => {
            if let Some(map) = opaque.downcast_ref::<JsMap>() {
                let len = map.entries.borrow().len();
                return collection_methods::map_member(&map.entries, name, len);
            }
            if let Some(set) = opaque.downcast_ref::<JsSet>() {
                let len = set.members.borrow().len();
                return set_methods::member(&set.members, name, len);
            }
            if opaque
                .downcast_ref::<super::js_promise::JsPromise>()
                .is_some()
            {
                return promise_methods::member(value, name);
            }
            if let Some(regex) = opaque.downcast_ref::<JsRegex>() {
                if name == "source" {
                    return Some(Value::str(&regex.source));
                }
                if name == "flags" {
                    return Some(Value::str(&regex.flags));
                }
                return regex_methods::member(value, name);
            }
            None
        }
        Value::Native(native) => match native.name.as_ref() {
            "Array" => array_static(name),
            "Promise" => promise_static(name),
            _ => None,
        },
        _ => None,
    }
}

fn number_member(value: &Value, name: &str) -> Option<Value> {
    match name {
        "toString" => {
            let held = value.clone();
            Some(Native::holding(name, held, |_, receiver, _| {
                Ok(Value::str(to_string(receiver)))
            }))
        }
        "toFixed" => {
            let held = value.clone();
            Some(Native::holding(name, held, |_, receiver, a| {
                let digits = a
                    .positional
                    .first()
                    .and_then(|value| match value {
                        Value::Int(n) => Some(*n as usize),
                        Value::Float(f) => Some(*f as usize),
                        _ => None,
                    })
                    .unwrap_or(0);
                let number = super::values::number_of(receiver).unwrap_or(0.0);
                Ok(Value::str(format!("{number:.digits$}")))
            }))
        }
        _ => None,
    }
}

fn array_static(name: &str) -> Option<Value> {
    match name {
        "isArray" => Some(Native::value("isArray", |_, a| {
            Ok(Value::Bool(matches!(
                a.positional.first(),
                Some(Value::List(_))
            )))
        })),
        "from" => Some(Native::value("from", |i, a| {
            let Some(source) = a.positional.first() else {
                return Ok(Value::list(vec![]));
            };
            Ok(Value::list(i.elements(source)?))
        })),
        _ => None,
    }
}

fn promise_static(name: &str) -> Option<Value> {
    match name {
        "resolve" => Some(Native::value("resolve", |_, a| {
            Ok(promise_of(
                a.positional.first().cloned().unwrap_or(Value::None),
            ))
        })),
        "reject" => Some(Native::value("reject", |_, a| {
            Ok(rejected(
                a.positional.first().cloned().unwrap_or(Value::None),
            ))
        })),
        "all" => Some(Native::value("all", |_, a| {
            let values = match a.positional.first() {
                Some(Value::List(list)) => list
                    .borrow()
                    .iter()
                    .map(super::values::awaited)
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap_or_default(),
                _ => vec![],
            };
            Ok(promise_of(Value::list(values)))
        })),
        _ => None,
    }
}
