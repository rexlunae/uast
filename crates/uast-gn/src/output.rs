//! A value written out as GN writes a `generated_file`'s contents, by its
//! `output_conversion` (GN reference, "io_conversion").
use crate::output_conversion::OutputConversion;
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
        // What the machine could not say is written as its answer, or as
        // nothing.
        Value::Unknown(u) => u
            .machine
            .as_ref()
            .map_or_else(String::new, |m| printed(m, quote)),
    }
}

/// The text `value` is written as under `conversion`, as GN's
/// `ConvertValueToOutput` writes it.
pub(crate) fn render(value: &Value, conversion: OutputConversion) -> Result<String, String> {
    Ok(match conversion {
        OutputConversion::Default => match value {
            Value::List(_) => lines(value)?,
            other => printed(other, false),
        },
        OutputConversion::ListLines => lines(value)?,
        // A string as it is; anything else printed, in quotes (whose own
        // strings are quoted and escaped as GN quotes them).
        OutputConversion::String => match value {
            Value::None => String::new(),
            Value::Str(s) => s.to_string(),
            other => format!("\"{}\"", printed(other, false)),
        },
        // A string in quotes, as it is; anything else printed.
        OutputConversion::Value => match value {
            Value::None => String::new(),
            Value::Str(s) => format!("\"{s}\""),
            other => printed(other, false),
        },
        OutputConversion::Json => {
            let mut out = String::new();
            match value {
                Value::Scope(..) | Value::List(_) => json(value, 1, &mut out),
                other => out.push_str(&format!("\"{}\"", printed(other, false))),
            }
            out
        }
        OutputConversion::Scope => match value {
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
/// spaces deeper for each level, keys in order, strings escaped as JSON
/// strings, and other values as GN prints them.
fn json(value: &Value, indent: usize, out: &mut String) {
    let pad = |n: usize| "  ".repeat(n);
    let item = |value: &Value, out: &mut String| match value {
        Value::Scope(..) | Value::List(_) => json(value, indent + 1, out),
        Value::Str(s) => json_string(s, out),
        other => out.push_str(&printed(other, false)),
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
        Value::Str(s) => json_string(s, out),
        other => out.push_str(&printed(other, false)),
    }
}

/// `s` as a JSON string, escaped as GN's JSON writer escapes it
/// (`base::EscapeJSONString`): quotes, backslashes and control
/// characters, and `<` and the line and paragraph separators as well.
fn json_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '<' => out.push_str("\\u003C"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 32 => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
