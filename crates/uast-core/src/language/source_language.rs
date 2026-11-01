use super::{LanguageError, LanguageTag};
use crate::{AttributeValue, DialectId};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// The identity written on a source tree: a grammar or a human language.
/// Grammar names are never wrapped in BCP 47 tags.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum SourceLanguage {
    Rust,
    TypeScript,
    JavaScript,
    Json,
    Python,
    Yaml,
    Tsx,
    Natural(LanguageTag),
}

impl SourceLanguage {
    pub fn grammar(&self) -> Option<DialectId> {
        match self {
            Self::Rust => Some(DialectId::RUST),
            Self::TypeScript => Some(DialectId::TYPESCRIPT),
            Self::JavaScript => Some(DialectId::JAVASCRIPT),
            Self::Json => Some(DialectId::JSON),
            Self::Python => Some(DialectId::PYTHON),
            Self::Yaml => Some(DialectId::YAML),
            Self::Tsx => Some(DialectId::TSX),
            Self::Natural(_) => None,
        }
    }

    pub fn natural_language(&self) -> Option<&LanguageTag> {
        match self {
            Self::Natural(tag) => Some(tag),
            Self::Rust
            | Self::TypeScript
            | Self::JavaScript
            | Self::Json
            | Self::Python
            | Self::Yaml
            | Self::Tsx => None,
        }
    }

    /// Decode an attribute exactly once at the wire boundary.
    pub fn from_attributes(
        attributes: &[(String, AttributeValue)],
    ) -> Result<Option<Self>, LanguageError> {
        attributes
            .iter()
            .find(|(key, _)| key == "language")
            .map(|(_, value)| {
                let text = value
                    .as_text()
                    .ok_or_else(|| LanguageError("language attribute must be text".into()))?;
                text.parse()
            })
            .transpose()
    }
}

impl FromStr for SourceLanguage {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "rust" => Ok(Self::Rust),
            "typescript" => Ok(Self::TypeScript),
            "javascript" => Ok(Self::JavaScript),
            "json" => Ok(Self::Json),
            "python" => Ok(Self::Python),
            "yaml" => Ok(Self::Yaml),
            "tsx" => Ok(Self::Tsx),
            _ => value.parse().map(Self::Natural),
        }
    }
}

impl TryFrom<&str> for SourceLanguage {
    type Error = LanguageError;
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl TryFrom<String> for SourceLanguage {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<SourceLanguage> for String {
    fn from(value: SourceLanguage) -> Self {
        value.to_string()
    }
}

impl fmt::Display for SourceLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rust => f.write_str("rust"),
            Self::TypeScript => f.write_str("typescript"),
            Self::JavaScript => f.write_str("javascript"),
            Self::Json => f.write_str("json"),
            Self::Python => f.write_str("python"),
            Self::Yaml => f.write_str("yaml"),
            Self::Tsx => f.write_str("tsx"),
            Self::Natural(tag) => tag.fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SourceLanguage;
    #[test]
    fn grammar_identity_and_bcp47_names_do_not_collide() {
        assert_eq!(
            "typescript".parse::<SourceLanguage>().unwrap(),
            SourceLanguage::TypeScript
        );
        let tsonga = "ts".parse::<SourceLanguage>().unwrap();
        assert!(matches!(tsonga, SourceLanguage::Natural(_)));
        assert_eq!(tsonga.to_string(), "ts");
        assert_eq!(
            "en-GB".parse::<SourceLanguage>().unwrap().to_string(),
            "en-GB"
        );
        for bad in ["", "english:auto", "en--GB", "gibberish"] {
            assert!(bad.parse::<SourceLanguage>().is_err(), "{bad}");
        }
    }

    #[test]
    fn malformed_language_attributes_are_errors() {
        use crate::AttributeValue;
        for value in [
            AttributeValue::Flag(true),
            AttributeValue::Text("en--GB".into()),
            AttributeValue::Text("english:auto".into()),
        ] {
            assert!(SourceLanguage::from_attributes(&[("language".into(), value)]).is_err());
        }
        assert_eq!(SourceLanguage::from_attributes(&[]).unwrap(), None);
    }
}
