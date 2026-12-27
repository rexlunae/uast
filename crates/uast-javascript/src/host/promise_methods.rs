use super::js_promise::JsPromise;
use super::values::{awaited, promise_of};
use uast_eval::{Arguments, ErrorKind, Native, Value};

/// The members of a JavaScript `Promise`.
pub(crate) fn member(value: &Value, name: &str) -> Option<Value> {
    let held = value.clone();
    match name {
        "then" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Opaque(opaque) = receiver else {
                return Err(i.error(ErrorKind::Type, "then requires a promise"));
            };
            let Some(promise) = opaque.downcast_ref::<JsPromise>() else {
                return Err(i.error(ErrorKind::Type, "then requires a promise"));
            };
            if promise.rejected {
                if let Some(callback) = a.positional.get(1) {
                    let reason = promise.value.clone();
                    return i.call(callback, Arguments::new(vec![reason]));
                }
                return Ok(receiver.clone());
            }
            let Some(callback) = a.positional.first() else {
                return Ok(receiver.clone());
            };
            let value =
                awaited(receiver).map_err(|message| i.error(ErrorKind::Runtime, &message))?;
            let result = i.call(callback, Arguments::new(vec![value]))?;
            Ok(promise_of(awaited(&result).unwrap_or(result)))
        })),
        "catch" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Opaque(opaque) = receiver else {
                return Err(i.error(ErrorKind::Type, "catch requires a promise"));
            };
            let Some(promise) = opaque.downcast_ref::<JsPromise>() else {
                return Err(i.error(ErrorKind::Type, "catch requires a promise"));
            };
            if !promise.rejected {
                return Ok(receiver.clone());
            }
            let Some(callback) = a.positional.first() else {
                return Ok(receiver.clone());
            };
            let reason = promise.value.clone();
            i.call(callback, Arguments::new(vec![reason]))
        })),
        "finally" => Some(Native::holding(name, held, |i, receiver, a| {
            if let Some(callback) = a.positional.first() {
                i.call(callback, Arguments::new(vec![]))?;
            }
            Ok(receiver.clone())
        })),
        _ => None,
    }
}
