use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// The name of a UD morphological feature: `Case`, `Number`, `VerbForm`, or a
/// layered name such as `Number[psor]`.
///
/// UD lists universal features but lets each language add its own, so the set
/// is open; the name is checked for the shape UD requires (an uppercase letter,
/// then letters and digits, then an optional `[layer]` of lowercase letters and
/// digits).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FeatureName(String);

impl FeatureName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for FeatureName {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (base, layer) = match value.split_once('[') {
            Some((base, rest)) => (base, rest.strip_suffix(']').filter(|l| !l.is_empty())),
            None => (value, Some("")),
        };
        let well_formed = base
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_uppercase())
            && base.bytes().all(|byte| byte.is_ascii_alphanumeric())
            && layer.is_some_and(|layer| {
                layer
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            });
        if !well_formed {
            return Err(LanguageError(format!("{value:?} is not a UD feature name")));
        }
        Ok(Self(value.to_string()))
    }
}

impl TryFrom<String> for FeatureName {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<FeatureName> for String {
    fn from(value: FeatureName) -> Self {
        value.0
    }
}

impl fmt::Display for FeatureName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
