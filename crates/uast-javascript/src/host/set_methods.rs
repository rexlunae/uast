use super::js_set::JsSet;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Native, Value};

/// The members of a JavaScript `Set`.
pub(crate) fn member(value: &Value, name: &str, len: usize) -> Option<Value> {
    if name == "size" {
        return Some(Value::Int(len as i128));
    }
    let held = value.clone();
    match name {
        "add" => Some(Native::holding(name, held, |i, receiver, a| {
            let set = js_set(i, receiver, "Set.add requires a set")?;
            let value = a.positional.first().cloned().unwrap_or(Value::None);
            set.members
                .borrow_mut()
                .insert(value, Value::Bool(true))
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(receiver.clone())
        })),
        "has" => Some(Native::holding(name, held, |i, receiver, a| {
            let set = js_set(i, receiver, "Set.has requires a set")?;
            let value = a.positional.first().cloned().unwrap_or(Value::None);
            Ok(Value::Bool(
                set.members.borrow().get(&value).ok().flatten().is_some(),
            ))
        })),
        "delete" => Some(Native::holding(name, held, |i, receiver, a| {
            let set = js_set(i, receiver, "Set.delete requires a set")?;
            let value = a.positional.first().cloned().unwrap_or(Value::None);
            let removed = set
                .members
                .borrow_mut()
                .remove(&value)
                .map_err(|error| i.error(ErrorKind::Type, &format!("{error:?}")))?;
            Ok(Value::Bool(removed.is_some()))
        })),
        "clear" => Some(Native::holding(name, held, |i, receiver, _| {
            let set = js_set(i, receiver, "Set.clear requires a set")?;
            set.members.borrow_mut().clear();
            Ok(Value::None)
        })),
        "values" => Some(Native::holding(name, held, |i, receiver, _| {
            let set = js_set(i, receiver, "Set.values requires a set")?;
            Ok(Value::list(set.members.borrow().keys()))
        })),
        "forEach" => Some(Native::holding(name, held, |i, receiver, a| {
            let set = js_set(i, receiver, "Set.forEach requires a set")?;
            let Some(callback) = a.positional.first().cloned() else {
                return Err(i.error(ErrorKind::Type, "Set.forEach requires a callback"));
            };
            let items = set.members.borrow().keys();
            for item in items {
                i.call(&callback, Arguments::new(vec![item.clone(), item]))?;
            }
            Ok(Value::None)
        })),
        _ => None,
    }
}

fn js_set<'a>(
    i: &mut Interpreter,
    receiver: &'a Value,
    message: &str,
) -> Result<&'a JsSet, Exception> {
    let Value::Opaque(opaque) = receiver else {
        return Err(i.error(ErrorKind::Type, message));
    };
    opaque
        .downcast_ref::<JsSet>()
        .ok_or_else(|| i.error(ErrorKind::Type, message))
}
