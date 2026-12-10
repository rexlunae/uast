use serde::{Deserialize, Serialize};
use uast_core::Feature;

/// When a clause may go without a subject.
///
/// English states one except in the imperative ("Run!"); Spanish marks person
/// and number on the verb and drops it ("Vengo."). Making that a property of
/// the profile is what lets one reader read both languages without guessing at
/// a missing word.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NullSubject {
    /// Always stated.
    Never,
    /// Allowed when the verb carries any of these features.
    When(Vec<Feature>),
    /// Always allowed: the verb agrees with a subject it does not write.
    Always,
}

impl NullSubject {
    /// Allowed when the verb carries one of `features`.
    ///
    /// ```
    /// use uast_natural_language::NullSubject;
    ///
    /// let english = NullSubject::when(&["Mood=Imp"]);
    /// assert_eq!(english, NullSubject::When(vec!["Mood=Imp".parse().expect("a UD feature")]));
    /// ```
    pub fn when(features: &[&str]) -> Self {
        Self::When(
            features
                .iter()
                .map(|feature| feature.parse().expect("a UD feature"))
                .collect(),
        )
    }

    /// Whether a verb carrying `features` may stand without one.
    pub fn allows(&self, features: &[Feature]) -> bool {
        match self {
            Self::Never => false,
            Self::Always => true,
            Self::When(wanted) => wanted.iter().any(|feature| features.contains(feature)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NullSubject;
    use uast_core::Feature;

    fn features(list: &[&str]) -> Vec<Feature> {
        list.iter()
            .map(|feature| feature.parse().expect("a UD feature"))
            .collect()
    }

    #[test]
    fn a_language_that_marks_person_drops_the_subject() {
        assert!(NullSubject::Always.allows(&[]));
        assert!(NullSubject::Always.allows(&features(&["Person=1"])));
    }

    #[test]
    fn an_imperative_may_stand_alone_but_a_past_tense_may_not() {
        let english = NullSubject::when(&["Mood=Imp"]);
        assert!(english.allows(&features(&["Mood=Imp"])));
        assert!(!english.allows(&features(&["Tense=Past"])));
        assert!(!NullSubject::Never.allows(&features(&["Mood=Imp"])));
    }
}
