//! Writing text into XML.

/// `text` with `&`, `<`, `>` and `"` escaped, for element content and
/// double-quoted attribute values alike. A character XML 1.0 cannot hold at
/// all (a control character other than tab, newline and carriage return, or a
/// noncharacter `U+FFFE`, `U+FFFF`) becomes `U+FFFD`, so the output always
/// parses.
pub(crate) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\t' | '\n' | '\r' => escaped.push(character),
            '\u{0}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}' => escaped.push('\u{FFFD}'),
            _ => escaped.push(character),
        }
    }
    escaped
}

/// The name a variable is written with: its styled characters when its style
/// is part of its identity (`𝐱`), so the style survives without presentation
/// markup.
pub(crate) fn variable_name(variable: &crate::Variable) -> String {
    match variable.variant() {
        Some(variant) => variable
            .name()
            .chars()
            .map(|character| variant.style(character).unwrap_or(character))
            .collect(),
        None => variable.name().to_string(),
    }
}
