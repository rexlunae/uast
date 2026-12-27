use super::display::number;
use super::js_map::JsMap;
use super::values::to_string;
use uast_eval::{Map, Value};

/// `JSON.stringify(value)`.
pub(crate) fn stringify(value: &Value) -> Result<String, String> {
    let mut out = String::new();
    write_value(value, &mut out)?;
    Ok(out)
}

fn write_value(value: &Value, out: &mut String) -> Result<(), String> {
    match value {
        Value::None => out.push_str("null"),
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Int(value) => out.push_str(&value.to_string()),
        Value::Float(value) => {
            if value.is_finite() {
                out.push_str(&number(*value));
            } else {
                out.push_str("null");
            }
        }
        Value::Str(text) => write_string(text, out),
        Value::List(list) => {
            out.push('[');
            for (at, element) in list.borrow().iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                write_value(element, out)?;
            }
            out.push(']');
        }
        Value::Map(map) => write_map(&map.borrow(), out)?,
        Value::Opaque(opaque) if opaque.downcast_ref::<JsMap>().is_some() => {
            let map = &opaque.downcast_ref::<JsMap>().expect("checked").entries;
            write_map(&map.borrow(), out)?;
        }
        other => {
            let text = to_string(other);
            write_string(&text, out);
        }
    }
    Ok(())
}

fn write_map(map: &Map, out: &mut String) -> Result<(), String> {
    out.push('{');
    for (at, (key, value)) in map.iter().enumerate() {
        if at > 0 {
            out.push(',');
        }
        write_string(&to_string(key), out);
        out.push(':');
        write_value(value, out)?;
    }
    out.push('}');
    Ok(())
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if (other as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", other as u32));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}
