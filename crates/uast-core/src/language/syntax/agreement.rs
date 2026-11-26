use super::{Feature, FeatureName, UniversalRelation};
use crate::DependencyRelation;
use serde::{Deserialize, Serialize};

/// Which features a dependent word takes from its head, and which relations
/// take them at all.
///
/// Agreement is a property of a language's grammar rather than of a word:
/// Spanish marks gender and number on determiners and adjectives, English marks
/// number on demonstratives and gender nowhere, and neither marks anything on
/// an adverb. A language profile names the features and the relations; the
/// projection itself is the same everywhere, which is why it lives here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agreement {
    /// The features a dependent copies from its head. Empty means the language
    /// marks no agreement at all.
    pub marked: Vec<FeatureName>,
    /// The relations whose words agree with their head -- `det` and `amod` in
    /// both languages here, and whatever else a language adds.
    pub relations: Vec<UniversalRelation>,
}

impl Agreement {
    /// A policy over the features `marked`, for the words bearing `relations`.
    ///
    /// ```
    /// use uast_core::{Agreement, UniversalRelation};
    ///
    /// let spanish = Agreement::new(&["Gender", "Number"], &[UniversalRelation::Det]);
    /// assert_eq!(spanish.marked.len(), 2);
    /// ```
    pub fn new(marked: &[&str], relations: &[UniversalRelation]) -> Self {
        Self {
            marked: marked
                .iter()
                .map(|name| name.parse().expect("a UD feature name"))
                .collect(),
            relations: relations.to_vec(),
        }
    }

    /// Whether a word bearing `relation` takes its head's features.
    pub fn agrees(&self, relation: &DependencyRelation) -> bool {
        self.relations.contains(&relation.relation)
    }

    /// The features of `head` that a dependent takes: those named in
    /// [`marked`](Self::marked), with the head's own values.
    ///
    /// A head that carries none of them yields nothing, so a dependent is
    /// never given a feature its language does not mark, and a language that
    /// marks nothing copies nothing.
    pub fn of(&self, head: &[Feature]) -> Vec<Feature> {
        self.marked
            .iter()
            .filter_map(|name| head.iter().find(|feature| &feature.name == name).cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Agreement;
    use crate::{Feature, UniversalRelation};

    fn feature(text: &str) -> Feature {
        text.parse().expect("a UD feature")
    }

    #[test]
    fn a_dependent_takes_the_marked_features_of_its_head() {
        let spanish = Agreement::new(&["Gender", "Number"], &[UniversalRelation::Det]);
        let head = [
            feature("Gender=Fem"),
            feature("Number=Sing"),
            feature("Case=Nom"),
        ];
        assert_eq!(
            spanish.of(&head),
            [feature("Gender=Fem"), feature("Number=Sing")]
        );
    }

    #[test]
    fn a_feature_the_language_does_not_mark_is_not_copied() {
        let english = Agreement::new(&["Number"], &[UniversalRelation::Det]);
        let head = [feature("Gender=Fem"), feature("Number=Plur")];
        assert_eq!(english.of(&head), [feature("Number=Plur")]);
    }

    #[test]
    fn agreement_is_only_for_the_relations_it_names() {
        let spanish = Agreement::new(
            &["Gender"],
            &[UniversalRelation::Det, UniversalRelation::Amod],
        );
        assert!(spanish.agrees(&"det".parse().expect("a relation")));
        assert!(spanish.agrees(&"amod".parse().expect("a relation")));
        assert!(!spanish.agrees(&"nsubj".parse().expect("a relation")));
    }

    #[test]
    fn a_policy_that_marks_nothing_copies_nothing() {
        let none = Agreement::new(&[], &[UniversalRelation::Det]);
        assert!(none.of(&[feature("Number=Plur")]).is_empty());
    }
}
