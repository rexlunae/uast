use super::js_regex::JsRegex;
use super::values::to_string;
use uast_eval::{ErrorKind, Native, Value};

/// The members of a JavaScript `RegExp`.
pub(crate) fn member(value: &Value, name: &str) -> Option<Value> {
    let held = value.clone();
    match name {
        "test" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Opaque(opaque) = receiver else {
                return Err(i.error(ErrorKind::Type, "test requires a RegExp"));
            };
            let Some(regex) = opaque.downcast_ref::<JsRegex>() else {
                return Err(i.error(ErrorKind::Type, "test requires a RegExp"));
            };
            let text = a.positional.first().map(to_string).unwrap_or_default();
            Ok(Value::Bool(regex.regex.is_match(&text)))
        })),
        "exec" => Some(Native::holding(name, held, |i, receiver, a| {
            let Value::Opaque(opaque) = receiver else {
                return Err(i.error(ErrorKind::Type, "exec requires a RegExp"));
            };
            let Some(regex) = opaque.downcast_ref::<JsRegex>() else {
                return Err(i.error(ErrorKind::Type, "exec requires a RegExp"));
            };
            let text = a.positional.first().map(to_string).unwrap_or_default();
            Ok(match regex.regex.captures(&text) {
                Some(captures) => Value::list(
                    captures
                        .iter()
                        .map(|group| Value::str(group.map_or("", |matched| matched.as_str())))
                        .collect(),
                ),
                None => Value::None,
            })
        })),
        _ => None,
    }
}
