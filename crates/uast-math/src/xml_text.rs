//! Writing text into XML.

use uast_core::MathVariant;

use crate::Variable;

/// `text` with `&`, `<`, `>` and `"` escaped, and tab, newline and carriage
/// return written as references, for element content and double-quoted
/// attribute values alike. A character XML 1.0 cannot hold at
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
            // As references, so that XML's normalization of white space in
            // attributes and of line ends in text leaves them as they are.
            '\t' => escaped.push_str("&#x9;"),
            '\n' => escaped.push_str("&#xA;"),
            '\r' => escaped.push_str("&#xD;"),
            '\u{0}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}' => escaped.push('\u{FFFD}'),
            _ => escaped.push(character),
        }
    }
    escaped
}

/// The name a variable is written with, and the `uast1.mathvariant` value
/// the writer must attach beside it. A style that is part of the variable's
/// identity is written into the name as styled characters (`𝐱`) when every
/// character has a styled form that folds back to it, so no markup is
/// needed. Otherwise the exact name is written with its style's name, or with
/// `none` when the bare name alone would read back as another variable (an
/// unstyled `𝐱`, or a name with white space at its ends), so two variables
/// never share a written form.
pub(crate) fn variable_name(variable: &Variable) -> (String, Option<&'static str>) {
    let name = variable.name();
    let Some(variant) = variable.variant() else {
        let reads_back = crate::xml_meaning::variable(name) == *variable;
        return (name.to_string(), (!reads_back).then_some(NO_VARIANT));
    };
    let styled: Option<String> = name
        .chars()
        .map(|character| {
            variant
                .style(character)
                .filter(|&styled| MathVariant::fold(styled) == Some((character, variant)))
        })
        .collect();
    match styled {
        Some(styled)
            if !styled.is_empty() && crate::xml_meaning::variable(&styled) == *variable =>
        {
            (styled, None)
        }
        _ => (name.to_string(), Some(variant.name())),
    }
}

/// The `uast1.mathvariant` value of a variable with no style whose name is
/// to be read exactly as written.
pub(crate) const NO_VARIANT: &str = "none";
