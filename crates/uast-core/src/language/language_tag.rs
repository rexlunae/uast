use super::{LanguageError, registry_supplement};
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
    /// Whether the tags' known language features agree. An unspecified script
    /// or region can be refined independently by the other tag.
    pub fn is_compatible_with(&self, other: &Self) -> bool {
        fn agree<T: Eq>(left: Option<T>, right: Option<T>) -> bool {
            left.zip(right).is_none_or(|(left, right)| left == right)
        }

        let mut left_variants = self.0.variant_subtags().peekable();
        let mut right_variants = other.0.variant_subtags().peekable();
        let variants_agree = left_variants.peek().is_none()
            || right_variants.peek().is_none()
            || left_variants.eq(right_variants);
        let extensions_agree = self.0.extension_subtags().all(|(key, value)| {
            other
                .0
                .extension_subtags()
                .find(|(other_key, _)| key == *other_key)
                .is_none_or(|(_, other_value)| value == other_value)
        });
        self.0.full_language() == other.0.full_language()
            && agree(self.0.script(), other.0.script())
            && agree(self.0.region(), other.0.region())
            && agree(self.0.private_use(), other.0.private_use())
            && variants_agree
            && extensions_agree
    }

    /// The region subtag, such as `GB` in `en-GB`.
    pub fn region(&self) -> Option<&str> {
        self.0.region()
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
        validate(&tag).map_err(|e| LanguageError(e.to_string()))?;
        Ok(Self(tag))
    }
}

/// Validates `tag` against the IANA registry: the snapshot `language-tags`
/// embeds, extended by the subtags registered since (`registry_supplement`).
///
/// The crate stops at the first subtag it does not know, so each supplemental
/// subtag is swapped for one the crate knows and the tag is checked again;
/// that way a later subtag in the same tag is still checked.
fn validate(tag: &language_tags::LanguageTag) -> Result<(), language_tags::ValidationError> {
    use language_tags::ValidationError::*;

    let error = match tag.validate() {
        Ok(()) => return Ok(()),
        Err(error) => error,
    };
    let known = |table: &[&str], subtag: Option<&str>| {
        subtag.is_some_and(|subtag| table.binary_search(&subtag).is_ok())
    };
    let primary = tag.primary_language();
    let script = tag.script();
    let region = tag.region();
    let stand_in = match error {
        PrimaryLanguageNotInRegistry if known(&registry_supplement::LANGUAGES, Some(primary)) => {
            (primary, "und")
        }
        ScriptNotInRegistry if known(&registry_supplement::SCRIPTS, script) => {
            (script.unwrap_or_default(), "Zyyy")
        }
        RegionNotInRegistry if known(&registry_supplement::REGIONS, region) => {
            (region.unwrap_or_default(), "ZZ")
        }
        other => return Err(other),
    };
    let rewritten: Vec<&str> = tag
        .as_str()
        .split('-')
        .map(|subtag| {
            if subtag == stand_in.0 {
                stand_in.1
            } else {
                subtag
            }
        })
        .collect();
    let rewritten = language_tags::LanguageTag::parse(&rewritten.join("-"))
        .expect("swapping one subtag for a registered one keeps the tag well formed");
    validate(&rewritten)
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
        let latin: LanguageTag = "en-Latn".parse().unwrap();
        let arabic: LanguageTag = "en-Arab".parse().unwrap();
        assert!(latin.is_compatible_with(&gb));
        assert!(gb.is_compatible_with(&latin));
        assert!(!latin.is_compatible_with(&arabic));
        let hans: LanguageTag = "zh-Hans".parse().unwrap();
        let hant: LanguageTag = "zh-Hant".parse().unwrap();
        assert!(!hans.is_compatible_with(&hant));
        let private: LanguageTag = "en-x-example".parse().unwrap();
        assert!(en.is_compatible_with(&private));
        assert!(private.is_compatible_with(&private));
        let other_private: LanguageTag = "en-x-other".parse().unwrap();
        assert!(!private.is_compatible_with(&other_private));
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

    #[test]
    fn subtags_registered_after_the_embedded_registry_validate() {
        // Toki Pona was registered in 2022, after language-tags 0.3.2's
        // snapshot, as were the Kawi script and the region Sark.
        for tag in ["tok", "tok-Latn", "kaw-Kawi", "en-CQ", "tok-Kawi-CQ"] {
            assert!(tag.parse::<LanguageTag>().is_ok(), "{tag}");
        }
        // A supplemental subtag does not excuse an unregistered one beside it.
        for tag in ["tok-Zzzq", "tok-YY", "xqq"] {
            assert!(tag.parse::<LanguageTag>().is_err(), "{tag}");
        }
    }

    #[test]
    fn the_registry_supplement_is_sorted_for_binary_search() {
        use super::registry_supplement::{LANGUAGES, REGIONS, SCRIPTS};
        for table in [&LANGUAGES[..], &SCRIPTS[..], &REGIONS[..]] {
            assert!(table.windows(2).all(|pair| pair[0] < pair[1]));
        }
    }
}
