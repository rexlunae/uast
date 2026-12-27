use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Map, Native, Value};

/// The members of a JavaScript `Map`.
pub(crate) fn map_member(entries: &Rc<RefCell<Map>>, name: &str, len: usize) -> Option<Value> {
    if name == "size" {
        return Some(Value::Int(len as i128));
    }
    let held = Value::Map(entries.clone());
    match name {
        "set" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Map(map) = receiver else {
                return Err(i.error(ErrorKind::Type, "Map.set requires a map"));
            };
            let key = a.positional.first().cloned().unwrap_or(Value::None);
            let value = a.positional.get(1).cloned().unwrap_or(Value::None);
            map.borrow_mut()
                .insert(key, value)
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(Value::Map(map.clone()))
        })),
        "get" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Map(map) = receiver else {
                return Err(i.error(ErrorKind::Type, "Map.get requires a map"));
            };
            let key = a.positional.first().cloned().unwrap_or(Value::None);
            let found = map
                .borrow()
                .get(&key)
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(found.unwrap_or(Value::None))
        })),
        "has" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Map(map) = receiver else {
                return Err(i.error(ErrorKind::Type, "Map.has requires a map"));
            };
            let key = a.positional.first().cloned().unwrap_or(Value::None);
            let found = map
                .borrow()
                .get(&key)
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(Value::Bool(found.is_some()))
        })),
        "delete" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Map(map) = receiver else {
                return Err(i.error(ErrorKind::Type, "Map.delete requires a map"));
            };
            let key = a.positional.first().cloned().unwrap_or(Value::None);
            let removed = map
                .borrow_mut()
                .remove(&key)
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(Value::Bool(removed.is_some()))
        })),
        "clear" => Some(Native::holding(name, held, |i, receiver, _| {
            let Value::Map(map) = receiver else {
                return Err(i.error(ErrorKind::Type, "Map.clear requires a map"));
            };
            map.borrow_mut().clear();
            Ok(Value::None)
        })),
        "keys" => Some(Native::holding(name, held, |i, receiver, _| {
            let Value::Map(map) = receiver else {
                return Err(i.error(ErrorKind::Type, "Map.keys requires a map"));
            };
            Ok(Value::list(map.borrow().keys()))
        })),
        "values" => Some(Native::holding(name, held, |i, receiver, _| {
            let Value::Map(map) = receiver else {
                return Err(i.error(ErrorKind::Type, "Map.values requires a map"));
            };
            Ok(Value::list(map.borrow().values()))
        })),
        "entries" => Some(Native::holding(name, held, |i, receiver, _| {
            let Value::Map(map) = receiver else {
                return Err(i.error(ErrorKind::Type, "Map.entries requires a map"));
            };
            let pairs = map
                .borrow()
                .iter()
                .map(|(key, value)| Value::list(vec![key.clone(), value.clone()]))
                .collect();
            Ok(Value::list(pairs))
        })),
        "forEach" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Map(map) = receiver else {
                return Err(i.error(ErrorKind::Type, "Map.forEach requires a map"));
            };
            let Some(callback) = a.positional.first().cloned() else {
                return Err(i.error(ErrorKind::Type, "Map.forEach requires a callback"));
            };
            let pairs: Vec<(Value, Value)> = map
                .borrow()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (key, value) in pairs {
                i.call(&callback, Arguments::new(vec![value, key]))?;
            }
            Ok(Value::None)
        })),
        _ => None,
    }
}
