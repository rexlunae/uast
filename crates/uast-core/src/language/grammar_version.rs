//! The version or edition of an artificial language.

use super::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// A version, edition or standard of an artificial language: Python `3.12`,
/// Rust `2024`, C++ `23`, ECMAScript `2022`, HTML `5`.
///
/// Versions are open data — every language numbers its own and new ones keep
/// appearing — so the text is kept, but it is checked at the boundary: it is
/// non-empty and uses only ASCII letters, digits, `.`, `-`, `+` and `_`, so it
/// can never swallow the `@` or `:` of the wire form.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GrammarVersion(String);

impl GrammarVersion {
    /// The version as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for GrammarVersion {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.is_empty()
            || !value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
        {
            return Err(LanguageError(format!("{value:?} is not a grammar version")));
        }
        Ok(Self(value.to_string()))
    }
}

impl TryFrom<String> for GrammarVersion {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<GrammarVersion> for String {
    fn from(value: GrammarVersion) -> Self {
        value.0
    }
}

impl fmt::Display for GrammarVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::GrammarVersion;

    #[test]
    fn versions_are_checked_at_the_boundary() {
        for good in ["3.12", "2024", "23", "es2022", "5.4.6", "1.0.0-rc.1"] {
            assert_eq!(good.parse::<GrammarVersion>().unwrap().as_str(), good);
        }
        for bad in ["", "3 12", "a@b", "x:y", "é"] {
            assert!(bad.parse::<GrammarVersion>().is_err(), "{bad}");
        }
    }
}
