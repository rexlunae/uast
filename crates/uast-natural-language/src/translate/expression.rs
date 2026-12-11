use uast_core::{ConceptId, Feature, UPos};

/// One language's lexical expression of a language-neutral [`ConceptId`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Expression {
    pub(super) concept: ConceptId,
    pub(super) lemma: String,
    pub(super) upos: Option<UPos>,
    pub(super) features: Vec<Feature>,
}
