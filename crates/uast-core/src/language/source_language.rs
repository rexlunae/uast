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
    Java,
    Ada,
    Chat,
    Gguf,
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
            Self::Java => Some(DialectId::JAVA),
            Self::Ada => Some(DialectId::ADA),
            Self::Chat => Some(DialectId::CHAT),
            Self::Gguf => Some(DialectId::GGUF),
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
            | Self::Tsx
            | Self::Java
            | Self::Ada
            | Self::Chat
            | Self::Gguf => None,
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

impl SourceLanguage {
    // One grammar-name boundary shared by parsing and wire disambiguation.
    fn from_grammar_name(value: &str) -> Option<Self> {
        match value {
            "rust" => Some(Self::Rust),
            "typescript" => Some(Self::TypeScript),
            "javascript" => Some(Self::JavaScript),
            "json" => Some(Self::Json),
            "python" => Some(Self::Python),
            "yaml" => Some(Self::Yaml),
            "tsx" => Some(Self::Tsx),
            "java" => Some(Self::Java),
            "ada" => Some(Self::Ada),
            "chat" => Some(Self::Chat),
            "gguf" => Some(Self::Gguf),
            _ => None,
        }
    }
}

impl FromStr for SourceLanguage {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Some(language) = Self::from_grammar_name(value) {
            return Ok(language);
        }
        if let Some(value) = value.strip_prefix("natural:") {
            let tag: LanguageTag = value.parse()?;
            if Self::from_grammar_name(tag.as_str()).is_none() {
                return Err(LanguageError(
                    "natural: is reserved for tags that collide with grammar names".into(),
                ));
            }
            return Ok(Self::Natural(tag));
        }
        let tag: LanguageTag = value.parse()?;
        if Self::from_grammar_name(tag.as_str()).is_some() {
            return Err(LanguageError(format!(
                "human tag {tag} needs its natural: escape"
            )));
        }
        Ok(Self::Natural(tag))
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
            Self::Java => f.write_str("java"),
            Self::Ada => f.write_str("ada"),
            Self::Chat => f.write_str("chat"),
            Self::Gguf => f.write_str("gguf"),
            Self::Natural(tag) => {
                if Self::from_grammar_name(tag.as_str()).is_some() {
                    write!(f, "natural:{tag}")
                } else {
                    tag.fmt(f)
                }
            }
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
    fn ada_grammar_and_adangme_tag_have_distinct_identities() {
        assert_eq!(
            "ada".parse::<SourceLanguage>().unwrap(),
            SourceLanguage::Ada
        );
        let adangme: super::LanguageTag = "ada".parse().unwrap();
        let natural = SourceLanguage::Natural(adangme);
        assert_ne!(SourceLanguage::Ada, natural);
        assert_eq!(natural.to_string(), "natural:ada");
        assert_eq!("natural:ada".parse::<SourceLanguage>().unwrap(), natural);
        assert_eq!(
            serde_json::from_str::<SourceLanguage>(&serde_json::to_string(&natural).unwrap())
                .unwrap(),
            natural
        );
        assert!("natural:en".parse::<SourceLanguage>().is_err());
        assert!("ADA".parse::<SourceLanguage>().is_err());
        assert_eq!(
            "java".parse::<SourceLanguage>().unwrap(),
            SourceLanguage::Java
        );
        assert_eq!(SourceLanguage::Java.grammar(), Some(crate::DialectId::JAVA));
        assert_eq!(SourceLanguage::Ada.grammar(), Some(crate::DialectId::ADA));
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
