use super::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// A canonical BCP 47 tag for a human language, never a code grammar name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct LanguageTag(language_tags::LanguageTag);

impl LanguageTag {
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
    pub fn undetermined() -> Self {
        "und".parse().expect("registered undetermined language tag")
    }
    /// Whether either tag is an unspecialized range of the other.
    /// Specific regions and scripts still have to agree when both are known.
    pub fn is_compatible_with(&self, other: &Self) -> bool {
        self == other
            || self.0.is_language_range() && self.0.matches(&other.0)
            || other.0.is_language_range() && other.0.matches(&self.0)
    }

    pub fn is_undetermined(&self) -> bool {
        self.0.as_str() == "und"
    }
}

impl FromStr for LanguageTag {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let tag =
            language_tags::LanguageTag::parse(value).map_err(|e| LanguageError(e.to_string()))?;
        tag.validate().map_err(|e| LanguageError(e.to_string()))?;
        Ok(Self(tag))
    }
}

impl TryFrom<&str> for LanguageTag {
    type Error = LanguageError;
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl TryFrom<String> for LanguageTag {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<LanguageTag> for String {
    fn from(value: LanguageTag) -> Self {
        value.0.into_string()
    }
}

impl fmt::Display for LanguageTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Ord for LanguageTag {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl PartialOrd for LanguageTag {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageTag;
    #[test]
    fn compatibility_accepts_broad_tags_without_erasing_known_script_or_region() {
        let en: LanguageTag = "en".parse().unwrap();
        let gb: LanguageTag = "en-GB".parse().unwrap();
        let us: LanguageTag = "en-US".parse().unwrap();
        assert!(en.is_compatible_with(&gb));
        assert!(gb.is_compatible_with(&en));
        assert!(!gb.is_compatible_with(&us));
        let hans: LanguageTag = "zh-Hans".parse().unwrap();
        let hant: LanguageTag = "zh-Hant".parse().unwrap();
        assert!(!hans.is_compatible_with(&hant));
        let private: LanguageTag = "en-x-example".parse().unwrap();
        assert!(en.is_compatible_with(&private));
        assert!(private.is_compatible_with(&private));
    }

    #[test]
    fn tags_are_validated_and_canonicalized_at_the_boundary() {
        assert_eq!("EN-gb".parse::<LanguageTag>().unwrap().as_str(), "en-GB");
        assert_eq!(
            "zh-hans".parse::<LanguageTag>().unwrap().as_str(),
            "zh-Hans"
        );
        for bad in [
            "",
            "en--GB",
            "en-",
            "en-123456789",
            "not a tag",
            "gibberish",
        ] {
            assert!(bad.parse::<LanguageTag>().is_err(), "{bad}");
            assert!(serde_json::from_value::<LanguageTag>(serde_json::json!(bad)).is_err());
        }
    }
}
