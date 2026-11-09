use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// A language-specific subtype of a UD relation, the `tmod` of `obl:tmod`:
/// lowercase ASCII letters, as the UD validator requires.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RelationSubtype(String);

impl RelationSubtype {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for RelationSubtype {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let well_formed = !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_lowercase());
        if !well_formed {
            return Err(LanguageError(format!(
                "{value:?} is not a UD relation subtype"
            )));
        }
        Ok(Self(value.to_string()))
    }
}

impl TryFrom<String> for RelationSubtype {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<RelationSubtype> for String {
    fn from(value: RelationSubtype) -> Self {
        value.0
    }
}

impl fmt::Display for RelationSubtype {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
