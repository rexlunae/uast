use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// Scope of an IANA / ISO 639-3 language subtag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LanguageScope {
    /// An individual human language (`en`, `ru`, `nav`, `tok`).
    Individual,
    /// A macrolanguage encompassing several closely related languages (`zh`, `ar`, `ms`).
    Macrolanguage,
    /// A collection of languages (`gem`, `cel`, `sla`).
    Collection,
    /// A special-purpose tag (`und`, `mul`, `zxx`, `mis`).
    Special,
    /// A private-use tag (`qaa`..`qtz`).
    PrivateUse,
}

impl LanguageScope {
    /// Canonical lowercase IANA scope name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Individual => "individual",
            Self::Macrolanguage => "macrolanguage",
            Self::Collection => "collection",
            Self::Special => "special",
            Self::PrivateUse => "private-use",
        }
    }
}

impl fmt::Display for LanguageScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LanguageScope {
    type Err = LanguageError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "individual" => Ok(Self::Individual),
            "macrolanguage" => Ok(Self::Macrolanguage),
            "collection" => Ok(Self::Collection),
            "special" => Ok(Self::Special),
            "private-use" => Ok(Self::PrivateUse),
            other => Err(LanguageError(format!("{other:?} is not a language scope"))),
        }
    }
}
