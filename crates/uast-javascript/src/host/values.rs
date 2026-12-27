use super::display::{display, number};
use super::js_map::JsMap;
use super::js_promise::JsPromise;
use super::js_regex::JsRegex;
use super::js_set::JsSet;
use uast_eval::{Arguments, Exception, Interpreter, ParameterKind, Value};

/// The JavaScript `String(value)` of a value.
pub(crate) fn to_string(value: &Value) -> String {
    match value {
        Value::None => "undefined".into(),
        Value::Bool(value) => value.to_string(),
        Value::Int(value) => value.to_string(),
        Value::Float(value) => number(*value),
        Value::Str(text) => text.to_string(),
        Value::List(list) => list
            .borrow()
            .iter()
            .map(|element| {
                if matches!(element, Value::None) {
                    String::new()
                } else {
                    to_string(element)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Map(map) => {
            let _ = map;
            "[object Object]".into()
        }
        _ => display(value),
    }
}

/// The JavaScript `typeof` of a value.
pub(crate) fn type_of(value: &Value) -> &'static str {
    match value {
        Value::None => "undefined",
        Value::Bool(_) => "boolean",
        Value::Int(_) | Value::Float(_) => "number",
        Value::Str(_) | Value::Bytes(_) => "string",
        Value::Function(_) | Value::Native(_) | Value::Method(_) | Value::Class(_) => "function",
        _ => "object",
    }
}

/// The integer index a value denotes, when it denotes one.
pub(crate) fn index_of(value: &Value) -> Option<usize> {
    match value {
        Value::Int(value) if *value >= 0 => Some(*value as usize),
        Value::Float(value) if *value >= 0.0 && value.fract() == 0.0 => Some(*value as usize),
        Value::Bool(value) => Some(usize::from(*value)),
        Value::Str(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// The number a value denotes, when it denotes one.
pub(crate) fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::Int(value) => Some(*value as f64),
        Value::Float(value) => Some(*value),
        Value::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
        Value::Str(text) => text.trim().parse().ok(),
        Value::None => Some(0.0),
        _ => None,
    }
}

/// Sets a property or element of an object, list or host map, giving the
/// value that was set.
pub(crate) fn set_property(target: &Value, key: &Value, value: Value) -> Result<Value, String> {
    match target {
        Value::Object(object) => {
            let name = to_string(key);
            object.fields.borrow_mut().insert_str(&name, value.clone());
            Ok(value)
        }
        Value::Map(map) => {
            if map.borrow().is_data() {
                let name = to_string(key);
                map.borrow_mut().insert_str(&name, value.clone());
            } else {
                map.borrow_mut()
                    .insert(key.clone(), value.clone())
                    .map_err(|error| format!("{error:?}"))?;
            }
            Ok(value)
        }
        Value::List(list) => {
            let index = index_of(key).ok_or_else(|| "list index is not an integer".to_string())?;
            let mut list = list.borrow_mut();
            if index >= list.len() {
                list.resize(index + 1, Value::None);
            }
            list[index] = value.clone();
            Ok(value)
        }
        Value::Opaque(opaque) => {
            if let Some(map) = opaque.downcast_ref::<JsMap>() {
                map.entries
                    .borrow_mut()
                    .insert(key.clone(), value.clone())
                    .map_err(|error| format!("{error:?}"))?;
                Ok(value)
            } else if let Some(set) = opaque.downcast_ref::<JsSet>() {
                set.members
                    .borrow_mut()
                    .insert(key.clone(), value.clone())
                    .map_err(|error| format!("{error:?}"))?;
                Ok(value)
            } else {
                Err("cannot set a property on this value".into())
            }
        }
        Value::Function(closure) => {
            let name = to_string(key);
            closure.fields.borrow_mut().insert_str(&name, value.clone());
            Ok(value)
        }
        other => Err(format!("cannot set a property on a {}", other.kind_name())),
    }
}

/// The value a promise resolves to, or the value itself when it is not a
/// promise.
pub(crate) fn awaited(value: &Value) -> Result<Value, String> {
    match value {
        Value::Opaque(opaque) => match opaque.downcast_ref::<JsPromise>() {
            Some(promise) if promise.rejected() => Err(to_string(&promise.value())),
            Some(promise) => Ok(promise.value()),
            None => Ok(value.clone()),
        },
        other => Ok(other.clone()),
    }
}

/// A value as a promise resolves it, wrapping a plain value.
pub(crate) fn promise_of(value: Value) -> Value {
    Value::Opaque(std::rc::Rc::new(JsPromise::new(value, false)))
}

/// A rejected promise value.
pub(crate) fn rejected(reason: Value) -> Value {
    Value::Opaque(std::rc::Rc::new(JsPromise::new(reason, true)))
}

/// Calls a JavaScript function with the arguments the host gives it, keeping
/// only those its parameters bind (a function declaring the rest keeps them
/// all).
pub(crate) fn call_callback(
    i: &mut Interpreter,
    callback: &Value,
    mut arguments: Vec<Value>,
) -> Result<Value, Exception> {
    if let Value::Function(closure) = callback {
        let parameters = &closure.function().parameters;
        if !parameters
            .iter()
            .any(|parameter| parameter.kind == ParameterKind::Rest)
        {
            let positional = parameters
                .iter()
                .filter(|parameter| parameter.kind == ParameterKind::Positional)
                .count();
            arguments.truncate(positional);
        }
    }
    i.call(callback, Arguments::new(arguments))
}

/// A compiled regular expression as a value.
pub(crate) fn regex(pattern: &str, flags: &str) -> Result<Value, String> {
    Ok(Value::Opaque(std::rc::Rc::new(JsRegex::new(
        pattern, flags,
    )?)))
}
