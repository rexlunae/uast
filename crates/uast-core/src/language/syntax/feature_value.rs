use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// One value of a UD morphological feature: `Nom`, `Plur`, `3`. UD requires an
/// uppercase letter or digit first, then letters and digits.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FeatureValue(String);

impl FeatureValue {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for FeatureValue {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let well_formed = value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            && value.bytes().all(|byte| byte.is_ascii_alphanumeric());
        if !well_formed {
            return Err(LanguageError(format!(
                "{value:?} is not a UD feature value"
            )));
        }
        Ok(Self(value.to_string()))
    }
}

impl TryFrom<String> for FeatureValue {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<FeatureValue> for String {
    fn from(value: FeatureValue) -> Self {
        value.0
    }
}

impl fmt::Display for FeatureValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
