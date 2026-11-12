//! A value written out as GN writes a `generated_file`'s contents, by its
//! `output_conversion` (GN reference, "io_conversion").
use crate::value::Value;

/// A string as GN quotes it: in `"`, with `"` and `$` escaped, and a `\`
/// doubled only where it would otherwise escape what follows it.
pub(crate) fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    let mut hanging = false;
    for c in s.chars() {
        if hanging && matches!(c, '$' | '"' | '\\') {
            out.push('\\');
        }
        if matches!(c, '$' | '"') {
            out.push('\\');
        }
        out.push(c);
        hanging = c == '\\';
    }
    if hanging {
        out.push('\\');
    }
    out.push('"');
    out
}

/// `value` as GN prints it, a string quoted only when `quote` (an item of a
/// list or scope always is).
pub(crate) fn printed(value: &Value, quote: bool) -> String {
    match value {
        Value::None => "<void>".into(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Str(s) if quote => quoted(s),
        Value::Str(s) => s.to_string(),
        Value::List(items) => {
            let items: Vec<String> = items.iter().map(|v| printed(v, true)).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Scope(members, _) if members.is_empty() => "{ }".into(),
        Value::Scope(members, _) => {
            let mut out = String::from("{\n");
            for (name, value) in members.iter() {
                out.push_str(&format!("  {name} = {}\n", printed(value, true)));
            }
            out.push('}');
            out
        }
    }
}

/// The text `value` is written as under `conversion`: `""` (a list's
/// lines, or the value printed), `"list lines"`, `"string"`, `"value"`,
/// `"json"` or `"scope"`.
pub(crate) fn render(value: &Value, conversion: &str) -> Result<String, String> {
    Ok(match conversion {
        "" => match value {
            Value::List(_) => lines(value)?,
            other => printed(other, false),
        },
        "list lines" => lines(value)?,
        "string" | "value" => match value {
            Value::None => String::new(),
            Value::Str(s) => format!("\"{s}\""),
            other => printed(other, false),
        },
        "json" => {
            let mut out = String::new();
            match value {
                Value::Scope(..) | Value::List(_) => json(value, 1, &mut out),
                other => out.push_str(&format!("\"{}\"", printed(other, false))),
            }
            out
        }
        "scope" => match value {
            Value::Scope(members, _) => members
                .iter()
                .map(|(name, value)| format!("  {name} = {}\n", printed(value, true)))
                .collect(),
            other => {
                return Err(format!(
                    "output_conversion \"scope\" needs a scope, not a {}",
                    other.type_name()
                ));
            }
        },
        other => return Err(format!("{other:?} is not an output conversion")),
    })
}

/// A list's items, one to a line, strings as they are.
fn lines(value: &Value) -> Result<String, String> {
    match value {
        Value::List(items) => Ok(items
            .iter()
            .map(|item| format!("{}\n", printed(item, false)))
            .collect()),
        other => Err(format!(
            "output_conversion \"list lines\" needs a list, not a {}",
            other.type_name()
        )),
    }
}

/// A list or scope as GN writes JSON: an item or member to a line, two
/// spaces deeper for each level, keys in order, other values as GN prints
/// them.
fn json(value: &Value, indent: usize, out: &mut String) {
    let pad = |n: usize| "  ".repeat(n);
    let item = |value: &Value, out: &mut String| match value {
        Value::Scope(..) | Value::List(_) => json(value, indent + 1, out),
        other => out.push_str(&printed(other, true)),
    };
    match value {
        Value::List(items) => {
            out.push_str("[\n");
            for (i, value) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&pad(indent));
                item(value, out);
            }
            out.push('\n');
            out.push_str(&pad(indent - 1));
            out.push(']');
        }
        Value::Scope(members, _) => {
            out.push_str("{\n");
            for (i, (name, value)) in members.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&format!("{}\"{name}\": ", pad(indent)));
                item(value, out);
            }
            out.push('\n');
            out.push_str(&pad(indent - 1));
            out.push('}');
        }
        other => out.push_str(&printed(other, true)),
    }
}
