use serde::{Deserialize, Serialize};
use uast_core::LanguageError;

/// How a language writes a number: what separates its fraction from its whole
/// part, what separates groups of digits, and how many digits a group holds.
///
/// A number is the part of a text whose meaning is least ambiguous and whose
/// spelling is most local, so it is the part a pipeline must not pass through
/// verbatim. English writes `3,775.56`; Spanish writes `3.775,56`. The value is
/// the same, and only this record differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NumberFormat {
    pub decimal_separator: char,
    /// `None` for a language that writes no grouping separator at all.
    pub grouping_separator: Option<char>,
    /// Digits between grouping separators. `0` or `1` for a language that
    /// writes none.
    pub grouping_digits: u8,
}

impl NumberFormat {
    /// English: a point between the fraction and the whole, a comma between
    /// groups of three.
    pub fn english() -> Self {
        Self {
            decimal_separator: '.',
            grouping_separator: Some(','),
            grouping_digits: 3,
        }
    }

    /// Spanish: a comma for the fraction, a point between groups of three
    /// (`3.775,56`).
    pub fn spanish() -> Self {
        Self {
            decimal_separator: ',',
            grouping_separator: Some('.'),
            grouping_digits: 3,
        }
    }

    /// German: a comma for the fraction and a point between groups of three,
    /// as Spanish writes them; German also allows a thin space, which this
    /// record does not write.
    pub fn german() -> Self {
        Self::spanish()
    }

    /// A language that writes numbers the way the source did: a point for the
    /// fraction and no grouping written, so a value crosses unchanged.
    pub fn ungrouped() -> Self {
        Self {
            decimal_separator: '.',
            grouping_separator: None,
            grouping_digits: 0,
        }
    }

    /// Whether this format groups its digits at all.
    pub fn groups(&self) -> bool {
        self.grouping_separator.is_some() && self.grouping_digits > 1
    }

    /// The value of `text` as written in this format: the digits before the
    /// fraction and after it with no separator of either kind, and the sign
    /// when there is one. A number this format does not group is read with
    /// any grouping separator it holds ignored, because a source language's
    /// grouping is not this one's.
    ///
    /// Fails for text that is not a number in this format: a separator where a
    /// digit belongs, a second fraction, or groups of the wrong width.
    pub fn value(&self, text: &str) -> Result<String, LanguageError> {
        let (negative, body) = match text.strip_prefix('-') {
            Some(body) => (true, body),
            None => (false, text),
        };
        let (whole, fraction) = match body.split_once(self.decimal_separator) {
            Some((whole, fraction)) => (whole, Some(fraction)),
            None => (body, None),
        };
        if let Some(fraction) = fraction
            && (fraction.is_empty() || !fraction.chars().all(|c| c.is_ascii_digit()))
        {
            return Err(not_a_number(text));
        }
        // The whole part, split at the grouping separator when the format
        // groups and the text holds one. Text written without grouping is
        // digits of any width, and a separator that is not this format's
        // grouping is caught below as a non-digit rather than dropped.
        let mut digits = String::new();
        match self.grouping_separator {
            Some(separator) if self.groups() && whole.contains(separator) => {
                // A grouped number is written in full groups after the first,
                // and its first holds what is left: `3,775` and `23,775`.
                let width = usize::from(self.grouping_digits);
                let groups: Vec<&str> = whole.split(separator).collect();
                for (at, group) in groups.iter().enumerate() {
                    let full = match at {
                        0 => group.len() <= width,
                        _ => group.len() == width,
                    };
                    if group.is_empty() || !group.chars().all(|c| c.is_ascii_digit()) || !full {
                        return Err(not_a_number(text));
                    }
                    digits.push_str(group);
                }
            }
            _ if self.groups() => {
                if !whole.chars().all(|c| c.is_ascii_digit()) {
                    return Err(not_a_number(text));
                }
                digits.push_str(whole);
            }
            _ => {
                // A format that groups nothing keeps none of it either: any
                // grouping separator the text holds is dropped, so `3,775.56`
                // and `3.775,56` both read in the plain format.
                let stripped: String = whole
                    .chars()
                    .filter(|character| {
                        !matches!(character, ',' | '.' | ' ' | '\u{a0}' | '\u{202f}' | '\'')
                    })
                    .collect();
                if !stripped.chars().all(|c| c.is_ascii_digit()) {
                    return Err(not_a_number(text));
                }
                digits.push_str(&stripped);
            }
        }
        if digits.is_empty() {
            return Err(not_a_number(text));
        }
        let mut value = String::new();
        if negative {
            value.push('-');
        }
        value.push_str(&digits);
        if let Some(fraction) = fraction {
            value.push('.');
            value.push_str(fraction);
        }
        Ok(value)
    }

    /// `value`, a number written with a point before its fraction, as this
    /// format writes it -- grouped where the format groups, so `3775.56` is
    /// `3,775.56` in English and `3.775,56` in Spanish.
    ///
    /// This is the canonical spelling of a value; a source written without
    /// grouping can be written without it too (see
    /// [`Number`](crate::Number)).
    ///
    /// Fails only for text that is not a value: digits, an optional leading
    /// `-`, an optional point and its fraction.
    pub fn write(&self, value: &str) -> Result<String, LanguageError> {
        let (negative, body) = match value.strip_prefix('-') {
            Some(body) => (true, body),
            None => (false, value),
        };
        let (whole, fraction) = match body.split_once('.') {
            Some((whole, fraction)) => (whole, Some(fraction)),
            None => (body, None),
        };
        if whole.is_empty()
            || !whole.chars().all(|c| c.is_ascii_digit())
            || fraction.is_some_and(|f| f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()))
        {
            return Err(LanguageError::new(format!(
                "{value:?} is not a number: a value is digits, an optional point and its fraction"
            )));
        }
        let mut out = String::new();
        if negative {
            out.push('-');
        }
        let digits = whole.trim_start_matches('0');
        let digits = if digits.is_empty() { "0" } else { digits };
        if self.groups() {
            let width = usize::from(self.grouping_digits);
            let separator = self.grouping_separator.expect("a grouping separator");
            for (at, character) in digits.chars().enumerate() {
                if at > 0 && (digits.len() - at) % width == 0 {
                    out.push(separator);
                }
                out.push(character);
            }
        } else {
            out.push_str(digits);
        }
        if let Some(fraction) = fraction {
            out.push(self.decimal_separator);
            out.push_str(fraction);
        }
        Ok(out)
    }

    /// Whether `text` is a number written in this format.
    pub fn accepts(&self, text: &str) -> bool {
        self.value(text).is_ok()
    }
}

fn not_a_number(text: &str) -> LanguageError {
    LanguageError::new(format!("{text:?} is not a number in this format"))
}

#[cfg(test)]
mod tests {
    use super::NumberFormat;

    #[test]
    fn a_number_is_read_as_its_value_and_written_as_the_language_spells_it() {
        let english = NumberFormat::english();
        let spanish = NumberFormat::spanish();
        assert_eq!(english.value("3,775.56").expect("a number"), "3775.56");
        assert_eq!(english.write("3775.56").expect("it writes"), "3,775.56");
        assert_eq!(spanish.write("3775.56").expect("it writes"), "3.775,56");
        assert_eq!(spanish.value("3.775,56").expect("a number"), "3775.56");
    }

    #[test]
    fn a_separator_in_the_wrong_place_is_not_a_number() {
        let english = NumberFormat::english();
        // `3.775,56` is neither: under English, the fraction would be "775,56".
        assert!(english.value("3.775,56").is_err());
        // Nor is Spanish reading an English number with grouping.
        assert!(NumberFormat::spanish().value("3776.24").is_err());
        assert!(english.value("1,2,3").is_err());
        assert!(english.value("12.").is_err());
        assert!(NumberFormat::spanish().value("12,5").is_ok());
        assert!(NumberFormat::spanish().value("1,234,567").is_err());
    }

    #[test]
    fn a_number_with_no_fraction_round_trips() {
        for format in [
            NumberFormat::english(),
            NumberFormat::spanish(),
            NumberFormat::german(),
        ] {
            let written = format.write("3775").expect("it writes");
            assert_eq!(format.value(&written).expect("a number"), "3775");
        }
    }

    #[test]
    fn an_ungrouped_format_ignores_the_grouping_it_reads() {
        let plain = NumberFormat::ungrouped();
        assert!(!plain.groups());
        assert_eq!(plain.value("3,775.56").expect("a number"), "3775.56");
        assert_eq!(plain.write("3775.56").expect("it writes"), "3775.56");
    }
}
