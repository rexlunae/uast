use super::{DependencyAnalysis, Feature, FeatureName, UPos, UniversalRelation};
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
    /// Relations whose words a head agrees *with*, when it carries none of the
    /// marked features itself, and the part of speech of the words that do:
    /// a predicate adjective takes the gender and number of its subject, and a
    /// verb does not, so the pair is `(nsubj, Adj)`. A relation alone would put
    /// the subject's gender on its verb, which no language marks.
    #[serde(default)]
    pub from_dependent: Vec<(UniversalRelation, UPos)>,
}

impl Agreement {
    /// A policy over the features `marked`, for the words bearing `relations`.
    ///
    /// ```
    /// use uast_core::{Agreement, FeatureName, UniversalRelation};
    ///
    /// let spanish = Agreement::new(
    ///     &[FeatureName::GENDER, FeatureName::NUMBER],
    ///     &[UniversalRelation::Det],
    /// );
    /// assert_eq!(spanish.marked.len(), 2);
    /// ```
    pub fn new(marked: &[FeatureName], relations: &[UniversalRelation]) -> Self {
        Self {
            marked: marked.to_vec(),
            relations: relations.to_vec(),
            from_dependent: Vec::new(),
        }
    }

    /// The same policy, with a head also agreeing with the dependents bearing
    /// `relations` -- how a predicate adjective agrees with its subject.
    ///
    /// ```
    /// use uast_core::{Agreement, FeatureName, UPos, UniversalRelation};
    ///
    /// let spanish = Agreement::new(
    ///     &[FeatureName::GENDER, FeatureName::NUMBER],
    ///     &[UniversalRelation::Det],
    /// )
    ///     .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]);
    /// assert_eq!(spanish.from_dependent, [(UniversalRelation::Nsubj, UPos::Adj)]);
    /// ```
    pub fn taking_from(mut self, relations: &[(UniversalRelation, UPos)]) -> Self {
        self.from_dependent = relations.to_vec();
        self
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

    /// The marked features the word at `at` takes from the dependents named in
    /// [`from_dependent`](Self::from_dependent): the first of them to carry a
    /// feature decides it.
    ///
    /// This is agreement that runs against the tree's direction -- a predicate
    /// adjective agrees with its subject, which hangs from it -- and it is why
    /// that relation is named separately from [`relations`](Self::relations).
    pub fn of_dependents(&self, at: usize, analysis: &DependencyAnalysis) -> Vec<Feature> {
        let mut found: Vec<Feature> = Vec::new();
        let agreeing: Vec<UniversalRelation> = self
            .from_dependent
            .iter()
            .filter(|(_, upos)| *upos == analysis.words[at].upos)
            .map(|(relation, _)| *relation)
            .collect();
        if agreeing.is_empty() {
            return found;
        }
        for word in &analysis.words {
            if word.head != Some(at) || !agreeing.contains(&word.relation.relation) {
                continue;
            }
            for feature in self.of(&word.features) {
                if !found.iter().any(|seen| seen.name == feature.name) {
                    found.push(feature);
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::Agreement;
    use crate::{Feature, FeatureName, UniversalRelation};

    fn feature(text: &str) -> Feature {
        text.parse().expect("a UD feature")
    }

    #[test]
    fn a_dependent_takes_the_marked_features_of_its_head() {
        let spanish = Agreement::new(
            &[FeatureName::GENDER, FeatureName::NUMBER],
            &[UniversalRelation::Det],
        );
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
        let english = Agreement::new(&[FeatureName::NUMBER], &[UniversalRelation::Det]);
        let head = [feature("Gender=Fem"), feature("Number=Plur")];
        assert_eq!(english.of(&head), [feature("Number=Plur")]);
    }

    #[test]
    fn agreement_is_only_for_the_relations_it_names() {
        let spanish = Agreement::new(
            &[FeatureName::GENDER],
            &[UniversalRelation::Det, UniversalRelation::Amod],
        );
        assert!(spanish.agrees(&"det".parse().expect("a relation")));
        assert!(spanish.agrees(&"amod".parse().expect("a relation")));
        assert!(!spanish.agrees(&"nsubj".parse().expect("a relation")));
    }

    #[test]
    fn a_head_takes_the_marked_features_of_its_subject() {
        use crate::DependencyAnalysis;
        // "La niña está cansada.": the predicate `cansada` is the root, and
        // agrees with its subject, which hangs from it.
        let analysis = DependencyAnalysis::from_conllu(
            "1\tLa\tel\tDET\t_\tGender=Fem|Number=Sing\t2\tdet\t_\t_\n\
             2\tniña\tniño\tNOUN\t_\tGender=Fem|Number=Sing\t3\tnsubj\t_\t_\n\
             3\tcansada\tcansado\tADJ\t_\t_\t0\troot\t_\t_\n",
        )
        .expect("a well-formed analysis");
        let spanish = Agreement::new(
            &[FeatureName::GENDER, FeatureName::NUMBER],
            &[UniversalRelation::Det],
        )
        .taking_from(&[(UniversalRelation::Nsubj, crate::UPos::Adj)]);
        assert_eq!(
            spanish.of_dependents(2, &analysis),
            [feature("Gender=Fem"), feature("Number=Sing")]
        );
        assert!(spanish.of_dependents(0, &analysis).is_empty());
    }

    #[test]
    fn a_policy_that_marks_nothing_copies_nothing() {
        let none = Agreement::new(&[], &[UniversalRelation::Det]);
        assert!(none.of(&[feature("Number=Plur")]).is_empty());
    }
}
