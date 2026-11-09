use crate::language::Feature;
use serde::{Deserialize, Serialize};

/// A shorthand for a common inflection, standing for the Universal
/// Dependencies features it sets.
///
/// An [`Inflection`](crate::Inflection) stores features, not a category,
/// because one form usually carries several at once: Latin *amābāmus* is first
/// person, plural, imperfect, indicative and active. A category names a
/// frequent bundle so a lexicon can be written briefly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GrammaticalCategory {
    Plural,
    Genitive,
    PastTense,
    PresentParticiple,
    PastParticiple,
    Comparative,
    Superlative,
}

impl GrammaticalCategory {
    /// The UD features the category stands for, sorted by name.
    pub fn features(self) -> Vec<Feature> {
        let features: &[&str] = match self {
            Self::Plural => &["Number=Plur"],
            Self::Genitive => &["Case=Gen"],
            Self::PastTense => &["Tense=Past"],
            Self::PresentParticiple => &["Tense=Pres", "VerbForm=Part"],
            Self::PastParticiple => &["Tense=Past", "VerbForm=Part"],
            Self::Comparative => &["Degree=Cmp"],
            Self::Superlative => &["Degree=Sup"],
        };
        features
            .iter()
            .map(|feature| feature.parse().expect("a well-formed UD feature"))
            .collect()
    }
}
