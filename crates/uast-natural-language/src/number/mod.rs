use uast_core::LanguageError;

use crate::NumberFormat;

/// A number a text wrote: its value, and how much of that value the text
/// stated.
///
/// A pipeline that carried `3775.56` as a string could only hand it on, which
/// is how Spanish came to receive `3775.56` where it writes `3775,56`. Holding
/// the value apart from its spelling is what lets a number cross from one
/// language to another the way its meaning does and its spelling does not.
///
/// Two facts are kept beside the value, because a number is not written back
/// exactly as its value alone would be written. Japanese writes
/// `3775.56` with no grouping and `3,776.24` with it; both are values whose
/// spelling a translation should not silently change, so a number that the
/// source wrote in its own language's format is written the target's way
/// ([`Number::grouped`]), and one written without grouping stays ungrouped.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Number {
    /// The value as digits: an optional `-`, the whole part, an optional point
    /// and the fraction. No grouping, no local separator.
    pub value: Value,
    /// How many digits the fraction holds, including trailing zeros, which are
    /// part of what the source said. `3775.50` has two.
    pub fraction_digits: usize,
    /// Whether the source grouped its digits, so the target may group them
    /// too. A source written without grouping is written without it.
    pub grouped: bool,
}

impl Number {
    /// `text` read as a number in `format`: `3775.56` in English, `3.775,56`
    /// in Spanish, `3775,56` in either.
    ///
    /// Fails when the text is not a number in that format -- which is how a
    /// caller knows to leave a token that merely looks numeric alone.
    pub fn parse(text: &str, format: &NumberFormat) -> Result<Self, LanguageError> {
        let value = Value::read(text, format)?;
        Ok(Self {
            fraction_digits: value.fraction().len(),
            // A number the text grouped is written grouped again; one it did
            // not is not, whatever the format allows.
            grouped: format
                .grouping_separator
                .is_some_and(|separator| text.contains(separator)),
            value,
        })
    }

    /// `text` read as a number written without grouping: the shape a source
    /// language that groups nothing, or a text that did not group, hands on.
    pub fn plain(text: &str) -> Result<Self, LanguageError> {
        Self::parse(text, &NumberFormat::ungrouped())
    }

    /// Whether the value holds nothing after its point.
    pub fn is_integer(&self) -> bool {
        self.value.fraction().is_empty()
    }

    /// The number written as `format` writes it.
    ///
    /// The source's grouping decides grouping: a number the source grouped is
    /// written with the target's separators and groups, and one it did not is
    /// written without any, with only the fraction's separator changed. So
    /// `3775.56` becomes `3775,56` in Spanish and `3775.56` in English, while
    /// `3,775.56` becomes `3.775,56` in Spanish and `3,775.56` in English.
    pub fn write(&self, format: &NumberFormat) -> String {
        let mut out = String::new();
        if self.value.is_negative() {
            out.push('-');
        }
        let whole = self.value.whole();
        if self.grouped && format.groups() {
            let width = usize::from(format.grouping_digits);
            let separator = format.grouping_separator.expect("a grouping separator");
            for (at, character) in whole.chars().enumerate() {
                if at > 0 && (whole.len() - at).is_multiple_of(width) {
                    out.push(separator);
                }
                out.push(character);
            }
        } else {
            out.push_str(whole);
        }
        if self.fraction_digits > 0 {
            out.push(format.decimal_separator);
            out.push_str(self.value.fraction());
        }
        out
    }
}

impl std::fmt::Display for Number {
    /// The value with a point before its fraction, and no grouping: the
    /// spelling every language reads.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.value.to_string())
    }
}

mod value;

pub use value::Value;

#[cfg(test)]
mod tests;
