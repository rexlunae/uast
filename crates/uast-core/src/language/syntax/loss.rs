use super::FeatureName;
use crate::language::LanguageTag;

/// What a hop left behind, and why.
///
/// Translating through a language that does not grammaticalise a category loses
/// that category, and that is not a failure: Spanish's *casas* has a gender and
/// a number, Japanese has neither as a grammatical feature, and a chain Spanish
/// into Japanese into French cannot carry what the middle language has no word
/// for. What it must not do is carry it *silently* and let the third hop believe
/// it survived.
///
/// A loss is recorded per feature: which feature, how many words carried it, and
/// the language that could not say it. A caller can report it, a test can assert
/// on it, and a later hop that finds a word without the feature knows this is
/// why rather than inventing one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Loss {
    pub feature: FeatureName,
    /// How many words of the source carried the feature.
    pub words: usize,
    /// The language the feature could not cross into.
    pub language: LanguageTag,
}

impl Loss {
    /// One loss, of `feature` on `words` words, in `language`.
    pub fn new(feature: FeatureName, words: usize, language: &LanguageTag) -> Self {
        Self {
            feature,
            words,
            language: language.clone(),
        }
    }
}

impl std::fmt::Display for Loss {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} is not a grammatical feature of {} ({} word{})",
            self.feature,
            self.language,
            self.words,
            if self.words == 1 { "" } else { "s" }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Loss;
    use crate::language::LanguageTag;

    fn tag(code: &str) -> LanguageTag {
        code.parse().expect("a language tag")
    }

    #[test]
    fn a_loss_says_what_went_missing_and_where() {
        let loss = Loss::new("Gender".parse().expect("a feature name"), 1, &tag("ja"));
        assert_eq!(
            loss.to_string(),
            "Gender is not a grammatical feature of ja (1 word)"
        );
        assert_eq!(loss.words, 1);
        assert_eq!(loss.language.as_str(), "ja");
    }

    #[test]
    fn a_loss_of_several_words_counts_them() {
        let loss = Loss::new("Number".parse().expect("a feature name"), 3, &tag("ja"));
        assert!(loss.to_string().contains("3 words"), "{loss}");
    }
}
