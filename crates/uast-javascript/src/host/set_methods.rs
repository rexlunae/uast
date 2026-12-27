use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Map, Native, Value};

/// The members of a JavaScript `Set`.
pub(crate) fn member(members: &Rc<RefCell<Map>>, name: &str, len: usize) -> Option<Value> {
    if name == "size" {
        return Some(Value::Int(len as i128));
    }
    let held = Value::Map(members.clone());
    match name {
        "add" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Map(set) = receiver else {
                return Err(i.error(ErrorKind::Type, "Set.add requires a set"));
            };
            let value = a.positional.first().cloned().unwrap_or(Value::None);
            set.borrow_mut()
                .insert(value, Value::Bool(true))
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(Value::Map(set.clone()))
        })),
        "has" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Map(set) = receiver else {
                return Err(i.error(ErrorKind::Type, "Set.has requires a set"));
            };
            let value = a.positional.first().cloned().unwrap_or(Value::None);
            Ok(Value::Bool(
                set.borrow().get(&value).ok().flatten().is_some(),
            ))
        })),
        "delete" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Map(set) = receiver else {
                return Err(i.error(ErrorKind::Type, "Set.delete requires a set"));
            };
            let value = a.positional.first().cloned().unwrap_or(Value::None);
            let removed = set
                .borrow_mut()
                .remove(&value)
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(Value::Bool(removed.is_some()))
        })),
        "clear" => Some(Native::holding(name, held, |i, receiver, _| {
            let Value::Map(set) = receiver else {
                return Err(i.error(ErrorKind::Type, "Set.clear requires a set"));
            };
            set.borrow_mut().clear();
            Ok(Value::None)
        })),
        "values" => Some(Native::holding(name, held, |i, receiver, _| {
            let Value::Map(set) = receiver else {
                return Err(i.error(ErrorKind::Type, "Set.values requires a set"));
            };
            Ok(Value::list(set.borrow().keys()))
        })),
        "forEach" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Map(set) = receiver else {
                return Err(i.error(ErrorKind::Type, "Set.forEach requires a set"));
            };
            let Some(callback) = a.positional.first().cloned() else {
                return Err(i.error(ErrorKind::Type, "Set.forEach requires a callback"));
            };
            let items = set.borrow().keys();
            for item in items {
                i.call(&callback, Arguments::new(vec![item.clone(), item]))?;
            }
            Ok(Value::None)
        })),
        _ => None,
    }
}
