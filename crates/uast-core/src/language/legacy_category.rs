use crate::LanguageError;
use crate::language::{Feature, GrammaticalCategory};
use serde::Deserialize;

/// The `category` that inflections and lexeme matches carried before they
/// carried features, read only so that older lexicons and analyses load.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) enum LegacyCategory {
    Plural,
    Genitive,
    PastTense,
    PresentParticiple,
    PastParticiple,
    Comparative,
    Superlative,
    Other(String),
}

impl LegacyCategory {
    /// The UD features the category stands for. A custom `Other` label
    /// becomes the language-specific feature `Category=<Label>`, with its
    /// first letter capitalised as UD values require.
    pub(crate) fn features(self) -> Result<Vec<Feature>, LanguageError> {
        let category = match self {
            Self::Plural => GrammaticalCategory::Plural,
            Self::Genitive => GrammaticalCategory::Genitive,
            Self::PastTense => GrammaticalCategory::PastTense,
            Self::PresentParticiple => GrammaticalCategory::PresentParticiple,
            Self::PastParticiple => GrammaticalCategory::PastParticiple,
            Self::Comparative => GrammaticalCategory::Comparative,
            Self::Superlative => GrammaticalCategory::Superlative,
            Self::Other(label) => {
                let mut value = label.clone();
                if let Some(first) = value.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                let feature = format!("Category={value}").parse().map_err(|_| {
                    LanguageError(format!(
                        "legacy category {label:?} is not a UD feature value"
                    ))
                })?;
                return Ok(vec![feature]);
            }
        };
        Ok(category.features())
    }
}

#[cfg(test)]
mod tests {
    use super::LegacyCategory;

    #[test]
    fn a_custom_label_becomes_a_language_specific_feature() {
        let features = LegacyCategory::Other("habitual".to_string())
            .features()
            .unwrap();
        assert_eq!(features[0].to_string(), "Category=Habitual");
        assert!(
            LegacyCategory::Other("hab-2".to_string())
                .features()
                .is_err()
        );
        assert_eq!(
            LegacyCategory::Plural.features().unwrap()[0].to_string(),
            "Number=Plur"
        );
    }
}
