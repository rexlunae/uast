use super::{RelationSubtype, UniversalRelation};
use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// A UD dependency relation: a universal relation, optionally narrowed by a
/// language-specific subtype (`obl:tmod`, `nsubj:pass`, `compound:prt`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DependencyRelation {
    pub relation: UniversalRelation,
    pub subtype: Option<RelationSubtype>,
}

impl FromStr for DependencyRelation {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (relation, subtype) = match value.split_once(':') {
            Some((relation, subtype)) => (relation, Some(subtype.parse()?)),
            None => (value, None),
        };
        Ok(Self {
            relation: relation.parse()?,
            subtype,
        })
    }
}

impl TryFrom<String> for DependencyRelation {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<DependencyRelation> for String {
    fn from(value: DependencyRelation) -> Self {
        value.to_string()
    }
}

impl fmt::Display for DependencyRelation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.subtype {
            Some(subtype) => write!(f, "{}:{subtype}", self.relation),
            None => write!(f, "{}", self.relation),
        }
    }
}
