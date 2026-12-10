use serde::{Deserialize, Serialize};
use uast_core::{Feature, UPos};

/// A productive prefix rule used by [`AffixMorphology`](super::AffixMorphology)
/// to strip a bound prefix (such as Arabic definite `ال-` or Swahili verbal
/// markers) from a lexicon stem and recover its grammatical features.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffixRule {
    /// Parts of speech whose stems may take this prefix. Empty matches any.
    pub upos: Vec<UPos>,
    /// Literal prefix string stripped from the beginning of the word.
    pub prefix: String,
    /// Grammatical features contributed by this prefix.
    pub features: Vec<Feature>,
}

impl AffixRule {
    /// Creates a prefix rule over `upos` stripping `prefix` and attaching
    /// parsed UD `features`.
    pub fn prefix(upos: &[UPos], prefix: &str, features: &[&str]) -> Self {
        Self {
            upos: upos.to_vec(),
            prefix: prefix.to_string(),
            features: features
                .iter()
                .map(|feature| feature.parse().expect("a UD feature"))
                .collect(),
        }
    }

    /// Whether this rule applies to a stem with part of speech `upos`.
    pub fn applies_to(&self, upos: Option<UPos>) -> bool {
        self.upos.is_empty() || upos.is_some_and(|tag| self.upos.contains(&tag))
    }
}
