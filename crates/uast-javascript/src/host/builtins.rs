use super::builtin_objects;
use super::js_map::JsMap;
use super::js_promise::JsPromise;
use super::js_set::JsSet;
use super::values::{number_of, regex, to_string};
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Map, Native, Value};

/// The names the language itself binds: constructors, objects and global
/// functions.
pub(crate) fn global(name: &str) -> Option<Value> {
    match name {
        "undefined" => Some(Value::None),
        "console" => Some(builtin_objects::console()),
        "Math" => Some(builtin_objects::math()),
        "JSON" => Some(builtin_objects::json()),
        "Array" => Some(Native::value("Array", |_, a| {
            let length = match a.positional.first() {
                Some(Value::Int(n)) if *n >= 0 => *n as usize,
                Some(Value::Float(f)) if *f >= 0.0 => *f as usize,
                _ => 0,
            };
            Ok(Value::list(vec![Value::None; length]))
        })),
        "Map" => Some(Native::value("Map", |_, a| {
            let map = JsMap::new();
            if let Some(Value::List(pairs)) = a.positional.first() {
                for pair in pairs.borrow().iter() {
                    if let Value::List(entry) = pair {
                        let entry = entry.borrow();
                        if let (Some(key), Some(value)) = (entry.first(), entry.get(1)) {
                            let _ = map.entries.borrow_mut().insert(key.clone(), value.clone());
                        }
                    }
                }
            }
            Ok(Value::Opaque(Rc::new(map)))
        })),
        "Set" => Some(Native::value("Set", |_, a| {
            let set = JsSet::new();
            if let Some(Value::List(values)) = a.positional.first() {
                for value in values.borrow().iter() {
                    let _ = set
                        .members
                        .borrow_mut()
                        .insert(value.clone(), Value::Bool(true));
                }
            }
            Ok(Value::Opaque(Rc::new(set)))
        })),
        "RegExp" => Some(Native::value("RegExp", |i, a| {
            let pattern = a.positional.first().map(to_string).unwrap_or_default();
            let flags = a.positional.get(1).map(to_string).unwrap_or_default();
            regex(&pattern, &flags).map_err(|message| i.error(ErrorKind::Runtime, &message))
        })),
        "Error" | "TypeError" | "RangeError" | "ReferenceError" | "SyntaxError" => {
            let kind = name.to_string();
            Some(Native::value(name, move |_, a| {
                Ok(error_object(
                    &kind,
                    &a.positional.first().map(to_string).unwrap_or_default(),
                ))
            }))
        }
        "Promise" => Some(Native::value("Promise", |i, a| {
            let state = Rc::new(RefCell::new(JsPromise {
                value: Value::None,
                rejected: false,
            }));
            if let Some(executor) = a.positional.first() {
                let resolved = {
                    let state = state.clone();
                    Native::value("resolve", move |_, b| {
                        state.borrow_mut().value =
                            b.positional.first().cloned().unwrap_or(Value::None);
                        Ok(Value::None)
                    })
                };
                let rejected = {
                    let state = state.clone();
                    Native::value("reject", move |_, b| {
                        state.borrow_mut().value =
                            b.positional.first().cloned().unwrap_or(Value::None);
                        state.borrow_mut().rejected = true;
                        Ok(Value::None)
                    })
                };
                i.call(executor, Arguments::new(vec![resolved, rejected]))?;
            }
            Ok(Value::Opaque(state))
        })),
        "Number" => Some(Native::value("Number", |_, a| {
            Ok(Value::Float(
                a.positional.first().and_then(number_of).unwrap_or(0.0),
            ))
        })),
        "String" => Some(Native::value("String", |_, a| {
            Ok(Value::str(
                a.positional.first().map(to_string).unwrap_or_default(),
            ))
        })),
        "Boolean" => Some(Native::value("Boolean", |_, a| {
            Ok(Value::Bool(a.positional.first().is_some_and(Value::truthy)))
        })),
        "parseInt" => Some(Native::value("parseInt", |_, a| {
            let text = a.positional.first().map(to_string).unwrap_or_default();
            let text = text.trim();
            Ok(match text.parse::<i128>() {
                Ok(value) => Value::Int(value),
                Err(_) => Value::Float(
                    text.chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '-')
                        .collect::<String>()
                        .parse()
                        .unwrap_or(f64::NAN),
                ),
            })
        })),
        "parseFloat" => Some(Native::value("parseFloat", |_, a| {
            let text = a.positional.first().map(to_string).unwrap_or_default();
            Ok(Value::Float(text.trim().parse().unwrap_or(f64::NAN)))
        })),
        "isNaN" => Some(Native::value("isNaN", |_, a| {
            Ok(Value::Bool(
                a.positional
                    .first()
                    .and_then(number_of)
                    .is_none_or(f64::is_nan),
            ))
        })),
        _ => None,
    }
}

fn error_object(name: &str, message: &str) -> Value {
    let mut map = Map::new();
    map.insert_str("name", Value::str(name));
    map.insert_str("message", Value::str(message));
    Value::map(map)
}
