use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Native, Value};

/// The members of a JavaScript array that run a callback: `map`, `filter`,
/// `forEach`, `reduce`, `some` and `every`.
pub(crate) fn member(list: &Rc<RefCell<Vec<Value>>>, name: &str) -> Option<Value> {
    let held = Value::List(list.clone());
    match name {
        "map" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "map requires a list"));
            };
            let Some(callback) = a.positional.first().cloned() else {
                return Err(i.error(ErrorKind::Type, "map requires a callback"));
            };
            let items = list.borrow().clone();
            let mut out = Vec::with_capacity(items.len());
            for (at, item) in items.into_iter().enumerate() {
                let _ = at;
                out.push(i.call(&callback, Arguments::new(vec![item]))?);
            }
            Ok(Value::list(out))
        })),
        "filter" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "filter requires a list"));
            };
            let Some(callback) = a.positional.first().cloned() else {
                return Err(i.error(ErrorKind::Type, "filter requires a callback"));
            };
            let items = list.borrow().clone();
            let mut out = Vec::new();
            for (at, item) in items.into_iter().enumerate() {
                let _ = at;
                let keeps = i.call(&callback, Arguments::new(vec![item.clone()]))?;
                if i.truth(&keeps)? {
                    out.push(item);
                }
            }
            Ok(Value::list(out))
        })),
        "forEach" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "forEach requires a list"));
            };
            let Some(callback) = a.positional.first().cloned() else {
                return Err(i.error(ErrorKind::Type, "forEach requires a callback"));
            };
            let items = list.borrow().clone();
            for (at, item) in items.into_iter().enumerate() {
                let _ = at;
                i.call(&callback, Arguments::new(vec![item]))?;
            }
            Ok(Value::None)
        })),
        "reduce" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::List(list) = receiver else {
                return Err(i.error(ErrorKind::Type, "reduce requires a list"));
            };
            let Some(callback) = a.positional.first().cloned() else {
                return Err(i.error(ErrorKind::Type, "reduce requires a callback"));
            };
            let items = list.borrow().clone();
            let start = if a.positional.len() > 1 { 0 } else { 1 };
            let mut accumulator = match a.positional.get(1) {
                Some(initial) => initial.clone(),
                None => match items.first() {
                    Some(first) => first.clone(),
                    None => return Err(i.error(ErrorKind::Type, "reduce of empty list")),
                },
            };
            for (at, item) in items.into_iter().enumerate().skip(start) {
                let _ = at;
                accumulator = i.call(&callback, Arguments::new(vec![accumulator, item]))?;
            }
            Ok(accumulator)
        })),
        "some" => Some(string_test(name, held, false)),
        "every" => Some(string_test(name, held, true)),
        _ => None,
    }
}

fn string_test(name: &str, held: Value, every: bool) -> Value {
    Native::holding(name, held, move |i, receiver, a| {
        let Value::List(list) = receiver else {
            return Err(i.error(ErrorKind::Type, "test requires a list"));
        };
        let Some(callback) = a.positional.first().cloned() else {
            return Err(i.error(ErrorKind::Type, "test requires a callback"));
        };
        let items = list.borrow().clone();
        for (at, item) in items.into_iter().enumerate() {
            let _ = at;
            let holds = i.call(&callback, Arguments::new(vec![item]))?;
            let truth = i.truth(&holds)?;
            if truth != every {
                return Ok(Value::Bool(!every));
            }
        }
        Ok(Value::Bool(every))
    })
}
