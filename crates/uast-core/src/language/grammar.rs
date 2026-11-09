//! An artificial language and, optionally, which version of it.

use super::{GrammarName, GrammarVersion, LanguageError};
use crate::DialectId;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// An artificial language, optionally pinned to a version: `lua`,
/// `python@3.12`, `c++@23`, `rust@2024`.
///
/// Two versions of one language are different grammars when it matters
/// (Python 2 and 3), and the same grammar when no version is stated. The name
/// alone decides the node vocabulary: [`Grammar::dialect`] does not depend on
/// the version.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Grammar {
    pub name: GrammarName,
    pub version: Option<GrammarVersion>,
}

impl Grammar {
    pub const RUST: Self = Self::unversioned("rust");
    pub const TYPESCRIPT: Self = Self::unversioned("typescript");
    pub const JAVASCRIPT: Self = Self::unversioned("javascript");
    pub const JSON: Self = Self::unversioned("json");
    pub const PYTHON: Self = Self::unversioned("python");
    pub const YAML: Self = Self::unversioned("yaml");
    pub const TSX: Self = Self::unversioned("tsx");
    pub const JAVA: Self = Self::unversioned("java");
    pub const ADA: Self = Self::unversioned("ada");
    pub const CHAT: Self = Self::unversioned("chat");
    pub const XML: Self = Self::unversioned("xml");
    pub const GGUF: Self = Self::unversioned("gguf");

    const fn unversioned(name: &'static str) -> Self {
        Self {
            name: GrammarName::registered(name),
            version: None,
        }
    }

    /// The language with no version stated.
    pub fn new(name: GrammarName) -> Self {
        Self {
            name,
            version: None,
        }
    }

    /// The same language at `version`.
    pub fn at(self, version: GrammarVersion) -> Self {
        Self {
            version: Some(version),
            ..self
        }
    }

    /// The registry dialect that types this language's nodes, if any.
    pub fn dialect(&self) -> Option<DialectId> {
        self.name.dialect()
    }
}

impl FromStr for Grammar {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (name, version) = match value.split_once('@') {
            Some((name, version)) => (name, Some(version.parse()?)),
            None => (value, None),
        };
        Ok(Self {
            name: name.parse()?,
            version,
        })
    }
}

impl TryFrom<String> for Grammar {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Grammar> for String {
    fn from(value: Grammar) -> Self {
        value.to_string()
    }
}

impl fmt::Display for Grammar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.version {
            Some(version) => write!(f, "{}@{version}", self.name),
            None => self.name.fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Grammar;
    use crate::DialectId;

    #[test]
    fn constants_name_registered_grammars() {
        for (grammar, dialect) in [
            (Grammar::RUST, DialectId::RUST),
            (Grammar::TYPESCRIPT, DialectId::TYPESCRIPT),
            (Grammar::JAVASCRIPT, DialectId::JAVASCRIPT),
            (Grammar::JSON, DialectId::JSON),
            (Grammar::PYTHON, DialectId::PYTHON),
            (Grammar::YAML, DialectId::YAML),
            (Grammar::TSX, DialectId::TSX),
            (Grammar::JAVA, DialectId::JAVA),
            (Grammar::ADA, DialectId::ADA),
            (Grammar::CHAT, DialectId::CHAT),
            (Grammar::GGUF, DialectId::GGUF),
            (Grammar::XML, DialectId::XML),
        ] {
            assert_eq!(grammar.dialect(), Some(dialect), "{grammar}");
            assert_eq!(grammar.to_string().parse::<Grammar>().unwrap(), grammar);
        }
    }

    #[test]
    fn versions_ride_after_an_at_sign_and_do_not_change_the_dialect() {
        let python3: Grammar = "python@3.12".parse().unwrap();
        assert_eq!(python3.dialect(), Some(DialectId::PYTHON));
        assert_eq!(python3.version.as_ref().unwrap().as_str(), "3.12");
        assert_ne!(python3, Grammar::PYTHON);
        assert_eq!(python3.to_string(), "python@3.12");
        assert!("python@".parse::<Grammar>().is_err());
        assert!("@3".parse::<Grammar>().is_err());
        let cpp: Grammar = "c++@23".parse().unwrap();
        assert_eq!(cpp.dialect(), None);
    }
}
