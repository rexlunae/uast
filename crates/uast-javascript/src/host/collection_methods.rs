use super::js_map::JsMap;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Native, Value};

/// The members of a JavaScript `Map`.
pub(crate) fn map_member(value: &Value, name: &str, len: usize) -> Option<Value> {
    if name == "size" {
        return Some(Value::Int(len as i128));
    }
    let held = value.clone();
    match name {
        "set" => Some(Native::holding(name, held, |i, receiver, a| {
            let map = js_map(i, receiver, "Map.set requires a map")?;
            let key = a.positional.first().cloned().unwrap_or(Value::None);
            let value = a.positional.get(1).cloned().unwrap_or(Value::None);
            map.entries
                .borrow_mut()
                .insert(key, value)
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(receiver.clone())
        })),
        "get" => Some(Native::holding(name, held, |i, receiver, a| {
            let map = js_map(i, receiver, "Map.get requires a map")?;
            let key = a.positional.first().cloned().unwrap_or(Value::None);
            let found = map
                .entries
                .borrow()
                .get(&key)
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(found.unwrap_or(Value::None))
        })),
        "has" => Some(Native::holding(name, held, |i, receiver, a| {
            let map = js_map(i, receiver, "Map.has requires a map")?;
            let key = a.positional.first().cloned().unwrap_or(Value::None);
            let found = map
                .entries
                .borrow()
                .get(&key)
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(Value::Bool(found.is_some()))
        })),
        "delete" => Some(Native::holding(name, held, |i, receiver, a| {
            let map = js_map(i, receiver, "Map.delete requires a map")?;
            let key = a.positional.first().cloned().unwrap_or(Value::None);
            let removed = map
                .entries
                .borrow_mut()
                .remove(&key)
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(Value::Bool(removed.is_some()))
        })),
        "clear" => Some(Native::holding(name, held, |i, receiver, _| {
            let map = js_map(i, receiver, "Map.clear requires a map")?;
            map.entries.borrow_mut().clear();
            Ok(Value::None)
        })),
        "keys" => Some(Native::holding(name, held, |i, receiver, _| {
            let map = js_map(i, receiver, "Map.keys requires a map")?;
            Ok(Value::list(map.entries.borrow().keys()))
        })),
        "values" => Some(Native::holding(name, held, |i, receiver, _| {
            let map = js_map(i, receiver, "Map.values requires a map")?;
            Ok(Value::list(map.entries.borrow().values()))
        })),
        "entries" => Some(Native::holding(name, held, |i, receiver, _| {
            let map = js_map(i, receiver, "Map.entries requires a map")?;
            let pairs = map
                .entries
                .borrow()
                .iter()
                .map(|(key, value)| Value::list(vec![key.clone(), value.clone()]))
                .collect();
            Ok(Value::list(pairs))
        })),
        "forEach" => Some(Native::holding(name, held, |i, receiver, a| {
            let map = js_map(i, receiver, "Map.forEach requires a map")?;
            let Some(callback) = a.positional.first().cloned() else {
                return Err(i.error(ErrorKind::Type, "Map.forEach requires a callback"));
            };
            let pairs: Vec<(Value, Value)> = map
                .entries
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

fn js_map<'a>(
    i: &mut Interpreter,
    receiver: &'a Value,
    message: &str,
) -> Result<&'a JsMap, Exception> {
    let Value::Opaque(opaque) = receiver else {
        return Err(i.error(ErrorKind::Type, message));
    };
    opaque
        .downcast_ref::<JsMap>()
        .ok_or_else(|| i.error(ErrorKind::Type, message))
}
