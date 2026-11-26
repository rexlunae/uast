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

/// A number's value, as digits.
///
/// It is a newtype rather than a `String` because it is not text a reader sees:
/// it is normalized, with a point before its fraction whatever the language
/// writes there, and two equal values written differently in the source --
/// `3775.5` and `3,775.50`, once trimmed -- are the same value here.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Value(String);

impl Value {
    /// The value `text` spells in `format`: `3775,56` read as Spanish is
    /// `3775.56`.
    pub fn read(text: &str, format: &NumberFormat) -> Result<Self, LanguageError> {
        format.value(text).map(Self)
    }

    /// The digits of the value, normalized.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The digits before the point, without a sign.
    pub fn whole(&self) -> &str {
        let body = self.0.trim_start_matches('-');
        body.split_once('.').map_or(body, |(whole, _)| whole)
    }

    /// The digits after the point, or `""` when there are none.
    pub fn fraction(&self) -> &str {
        self.0.split_once('.').map_or("", |(_, fraction)| fraction)
    }

    /// Whether the value is negative.
    pub fn is_negative(&self) -> bool {
        self.0.starts_with('-')
    }
}

impl std::fmt::Display for Value {
    /// The value with a point before its fraction, whatever language it came
    /// from: `3775.56`.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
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

#[cfg(test)]
mod tests {
    use super::Number;
    use crate::NumberFormat;

    #[test]
    fn a_number_crosses_languages_by_value() {
        let japanese = NumberFormat::ungrouped();
        let spanish = NumberFormat::spanish();
        let english = NumberFormat::english();
        let height = Number::parse("3775.56", &japanese).expect("a number");
        assert_eq!(height.write(&spanish), "3775,56");
        assert_eq!(height.write(&english), "3775.56");
        assert_eq!(height.fraction_digits, 2);
        assert_eq!(height.value.as_str(), "3775.56");
    }

    #[test]
    fn a_grouped_source_is_grouped_in_the_target() {
        let english = NumberFormat::english();
        let spanish = NumberFormat::spanish();
        let height = Number::parse("3,776.24", &english).expect("a number");
        assert!(height.grouped);
        assert_eq!(height.write(&spanish), "3.776,24");
        // A number the Spanish wrote without grouping is written without it in
        // English too: the source did not group, and grouping is the source's
        // choice to make.
        let plain = Number::parse("3776,24", &spanish).expect("a number");
        assert!(!plain.grouped);
        assert_eq!(plain.write(&english), "3776.24");
    }

    #[test]
    fn trailing_zeros_are_part_of_what_the_source_said() {
        let number = Number::plain("2.50").expect("a number");
        assert_eq!(number.fraction_digits, 2);
        assert_eq!(number.write(&NumberFormat::spanish()), "2,50");
    }

    #[test]
    fn text_that_is_not_a_number_is_refused_so_it_is_left_alone() {
        assert!(Number::plain("m").is_err());
        assert!(Number::plain("3775.56").is_ok());
        // The plain format reads a grouped number by dropping its grouping.
        let grouped = Number::plain("3,775.56").expect("a number");
        assert_eq!(grouped.value.as_str(), "3775.56");
    }
}
