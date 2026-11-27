use uast_core::LanguageError;

use crate::NumberFormat;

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
