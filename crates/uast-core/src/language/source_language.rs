use super::{Grammar, LanguageError, LanguageTag};
use crate::{AttributeValue, DialectId};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// The identity written on a source tree: an artificial language or a human
/// one.
///
/// # Wire form
///
/// An artificial language is written `code:<name>[@<version>]` — `code:lua`,
/// `code:python@3.12`. No BCP 47 tag can begin with `code:`, so the two kinds
/// can never be confused, and registering a new grammar never changes what an
/// already-written human tag means: `lua` stays Luba-Lulua, `code:lua` is Lua.
///
/// A human language is written as its BCP 47 tag.
///
/// Trees written before the prefix existed named eleven grammars bare
/// ([`SourceLanguage::LEGACY_BARE_NAMES`]). Those spellings still read as the
/// grammar, and that set is frozen: it never grows. A human tag that is
/// spelled the same as one of them (Adangme, `ada`) is written
/// `natural:<tag>` so it reads back as itself.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum SourceLanguage {
    Grammar(Grammar),
    Natural(LanguageTag),
}

impl SourceLanguage {
    pub const RUST: Self = Self::Grammar(Grammar::RUST);
    pub const TYPESCRIPT: Self = Self::Grammar(Grammar::TYPESCRIPT);
    pub const JAVASCRIPT: Self = Self::Grammar(Grammar::JAVASCRIPT);
    pub const JSON: Self = Self::Grammar(Grammar::JSON);
    pub const PYTHON: Self = Self::Grammar(Grammar::PYTHON);
    pub const YAML: Self = Self::Grammar(Grammar::YAML);
    pub const TSX: Self = Self::Grammar(Grammar::TSX);
    pub const JAVA: Self = Self::Grammar(Grammar::JAVA);
    pub const ADA: Self = Self::Grammar(Grammar::ADA);
    pub const CHAT: Self = Self::Grammar(Grammar::CHAT);
    pub const GGUF: Self = Self::Grammar(Grammar::GGUF);
    pub const XML: Self = Self::Grammar(Grammar::XML);

    /// The grammar names that were written without a prefix before
    /// `code:` existed. Frozen: new grammars are only ever written prefixed.
    pub const LEGACY_BARE_NAMES: [&'static str; 11] = [
        "rust",
        "typescript",
        "javascript",
        "json",
        "python",
        "yaml",
        "tsx",
        "java",
        "ada",
        "chat",
        "gguf",
    ];

    const GRAMMAR_PREFIX: &'static str = "code:";
    const NATURAL_PREFIX: &'static str = "natural:";

    /// The registry dialect that types this language's nodes, if any.
    pub fn grammar(&self) -> Option<DialectId> {
        self.as_grammar().and_then(Grammar::dialect)
    }

    /// The artificial language, if this is one.
    pub fn as_grammar(&self) -> Option<&Grammar> {
        match self {
            Self::Grammar(grammar) => Some(grammar),
            Self::Natural(_) => None,
        }
    }

    pub fn natural_language(&self) -> Option<&LanguageTag> {
        match self {
            Self::Natural(tag) => Some(tag),
            Self::Grammar(_) => None,
        }
    }

    pub fn from_attributes(
        attributes: &[(String, AttributeValue)],
    ) -> Result<Option<Self>, LanguageError> {
        attributes
            .iter()
            .find(|(key, _)| *key == crate::AttributeKey::Language)
            .map(|(_, value)| {
                let text = value
                    .as_text()
                    .ok_or_else(|| LanguageError("language attribute must be text".into()))?;
                text.parse()
            })
            .transpose()
    }

    fn is_legacy_bare_name(value: &str) -> bool {
        Self::LEGACY_BARE_NAMES.contains(&value)
    }
}

impl FromStr for SourceLanguage {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Some(grammar) = value.strip_prefix(Self::GRAMMAR_PREFIX) {
            return Ok(Self::Grammar(grammar.parse()?));
        }
        if Self::is_legacy_bare_name(value) {
            return Ok(Self::Grammar(value.parse()?));
        }
        if let Some(value) = value.strip_prefix(Self::NATURAL_PREFIX) {
            let tag: LanguageTag = value.parse()?;
            if !Self::is_legacy_bare_name(tag.as_str()) {
                return Err(LanguageError(
                    "natural: is reserved for tags spelled like a legacy grammar name".into(),
                ));
            }
            return Ok(Self::Natural(tag));
        }
        let tag: LanguageTag = value.parse()?;
        if Self::is_legacy_bare_name(tag.as_str()) {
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

impl From<Grammar> for SourceLanguage {
    fn from(value: Grammar) -> Self {
        Self::Grammar(value)
    }
}

impl From<LanguageTag> for SourceLanguage {
    fn from(value: LanguageTag) -> Self {
        Self::Natural(value)
    }
}

impl fmt::Display for SourceLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Grammar(grammar) => write!(f, "{}{grammar}", Self::GRAMMAR_PREFIX),
            Self::Natural(tag) if Self::is_legacy_bare_name(tag.as_str()) => {
                write!(f, "{}{tag}", Self::NATURAL_PREFIX)
            }
            Self::Natural(tag) => tag.fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SourceLanguage;
    use crate::DialectId;

    #[test]
    fn grammar_identity_and_bcp47_names_do_not_collide() {
        assert_eq!(
            "code:typescript".parse::<SourceLanguage>().unwrap(),
            SourceLanguage::TYPESCRIPT
        );
        let tsonga = "ts".parse::<SourceLanguage>().unwrap();
        assert!(matches!(tsonga, SourceLanguage::Natural(_)));
        assert_eq!(tsonga.to_string(), "ts");
        assert_eq!(
            "en-GB".parse::<SourceLanguage>().unwrap().to_string(),
            "en-GB"
        );
        for bad in [
            "",
            "english:auto",
            "en--GB",
            "gibberish",
            "code:",
            "code:klingon",
        ] {
            assert!(bad.parse::<SourceLanguage>().is_err(), "{bad}");
        }
    }

    #[test]
    fn grammars_whose_names_are_human_tags_keep_both_meanings() {
        // `lua`, `css` and `xml` are registered ISO 639-3 codes (Luba-Lulua,
        // Southern Ohlone, Malaysian Sign Language). Bare, they stay human;
        // prefixed, they are the artificial languages.
        for name in [
            "lua", "css", "xml", "tcl", "nix", "elm", "coq", "csv", "dot",
        ] {
            let human = name.parse::<SourceLanguage>().unwrap();
            assert!(human.natural_language().is_some(), "{name}");
            assert_eq!(human.to_string(), name);
            let code = format!("code:{name}").parse::<SourceLanguage>().unwrap();
            assert!(code.as_grammar().is_some(), "{name}");
            assert_eq!(code.to_string(), format!("code:{name}"));
            assert_ne!(human, code);
        }
    }

    #[test]
    fn languages_that_are_not_tags_are_nameable_once_prefixed() {
        for name in [
            "go", "c", "c++", "sql", "haskell", "html", "markdown", "latex",
        ] {
            assert!(name.parse::<SourceLanguage>().is_err(), "{name} bare");
            let code = format!("code:{name}").parse::<SourceLanguage>().unwrap();
            assert_eq!(code.grammar(), None, "{name} has no dialect id");
        }
        let python3: SourceLanguage = "code:python@3.12".parse().unwrap();
        assert_eq!(python3.grammar(), Some(DialectId::PYTHON));
        assert_eq!(python3.to_string(), "code:python@3.12");
    }

    #[test]
    fn registry_grammars_without_a_legacy_spelling_need_the_prefix() {
        let tokenizer: SourceLanguage = "code:tokenizer".parse().unwrap();
        assert_eq!(tokenizer.grammar(), Some(DialectId::TOKENIZER));
        let safetensors: SourceLanguage = "code:safetensors".parse().unwrap();
        assert_eq!(safetensors.grammar(), Some(DialectId::SAFETENSORS));
        assert!("safetensors".parse::<SourceLanguage>().is_err());
    }

    #[test]
    fn legacy_bare_names_still_read_and_are_rewritten_prefixed() {
        for name in SourceLanguage::LEGACY_BARE_NAMES {
            let language = name.parse::<SourceLanguage>().unwrap();
            assert!(language.grammar().is_some(), "{name}");
            assert_eq!(language.to_string(), format!("code:{name}"));
            assert_eq!(
                language.to_string().parse::<SourceLanguage>().unwrap(),
                language
            );
        }
    }

    #[test]
    fn ada_grammar_and_adangme_tag_have_distinct_identities() {
        assert_eq!(
            "ada".parse::<SourceLanguage>().unwrap(),
            SourceLanguage::ADA
        );
        assert_eq!(
            "code:ada".parse::<SourceLanguage>().unwrap(),
            SourceLanguage::ADA
        );
        let adangme: super::LanguageTag = "ada".parse().unwrap();
        let natural = SourceLanguage::Natural(adangme);
        assert_ne!(SourceLanguage::ADA, natural);
        assert_eq!(natural.to_string(), "natural:ada");
        assert_eq!("natural:ada".parse::<SourceLanguage>().unwrap(), natural);
        assert_eq!(
            serde_json::from_str::<SourceLanguage>(&serde_json::to_string(&natural).unwrap())
                .unwrap(),
            natural
        );
        assert!("natural:en".parse::<SourceLanguage>().is_err());
        assert!("ADA".parse::<SourceLanguage>().is_err());
        assert_eq!(SourceLanguage::JAVA.grammar(), Some(DialectId::JAVA));
        assert_eq!(SourceLanguage::ADA.grammar(), Some(DialectId::ADA));
    }

    #[test]
    fn malformed_language_attributes_are_errors() {
        use crate::AttributeValue;
        for value in [
            AttributeValue::Flag(true),
            AttributeValue::Text("en--GB".into()),
            AttributeValue::Text("english:auto".into()),
            AttributeValue::Text("code:python@".into()),
        ] {
            assert!(SourceLanguage::from_attributes(&[("language".into(), value)]).is_err());
        }
        assert_eq!(SourceLanguage::from_attributes(&[]).unwrap(), None);
    }
}
