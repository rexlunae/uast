use super::js_map::JsMap;
use super::js_promise::JsPromise;
use super::js_regex::JsRegex;
use super::js_set::JsSet;
use uast_eval::Value;

/// A JavaScript number as the language prints it: integers without a decimal
/// point, NaN and Infinity by name.
pub(crate) fn number(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{}", value as i128)
    } else {
        format!("{value}")
    }
}

/// The value as console.log prints it.
pub(crate) fn display(value: &Value) -> String {
    match value {
        Value::None => "undefined".into(),
        Value::Bool(value) => value.to_string(),
        Value::Int(value) => value.to_string(),
        Value::Float(value) => number(*value),
        Value::Str(text) => text.to_string(),
        Value::Bytes(bytes) => crate::host::values::to_string(&Value::bytes(bytes.as_ref())),
        Value::List(list) => {
            let items: Vec<String> = list.borrow().iter().map(display).collect();
            if items.is_empty() {
                "[]".into()
            } else {
                format!("[ {} ]", items.join(", "))
            }
        }
        Value::Tuple(elements) => {
            let items: Vec<String> = elements.iter().map(display).collect();
            format!("[ {} ]", items.join(", "))
        }
        Value::Map(map) => {
            let entries: Vec<String> = map
                .borrow()
                .iter()
                .map(|(key, value)| format!("{}: {}", display(key), display(value)))
                .collect();
            if entries.is_empty() {
                "{}".into()
            } else {
                format!("{{ {} }}", entries.join(", "))
            }
        }
        Value::Function(closure) => format!("[Function: {}]", closure.name()),
        Value::Native(native) => format!("[Function: {}]", native.name),
        Value::Method(_) => "[Function]".into(),
        Value::Class(class) => format!("[class {}]", class.name),
        Value::Object(object) => format!("[object {}]", object.class.name),
        Value::Opaque(opaque) => {
            if let Some(map) = opaque.downcast_ref::<JsMap>() {
                let entries: Vec<String> = map
                    .entries
                    .borrow()
                    .iter()
                    .map(|(key, value)| format!("{} => {}", display(key), display(value)))
                    .collect();
                format!(
                    "Map({}) {{ {} }}",
                    map.entries.borrow().len(),
                    entries.join(", ")
                )
            } else if let Some(set) = opaque.downcast_ref::<JsSet>() {
                let items: Vec<String> = set.members.borrow().keys().iter().map(display).collect();
                format!(
                    "Set({}) {{ {} }}",
                    set.members.borrow().len(),
                    items.join(", ")
                )
            } else if let Some(regex) = opaque.downcast_ref::<JsRegex>() {
                format!("/{}/{}", regex.source, regex.flags)
            } else if opaque.downcast_ref::<JsPromise>().is_some() {
                "Promise {}".into()
            } else {
                "[object Object]".into()
            }
        }
    }
}
