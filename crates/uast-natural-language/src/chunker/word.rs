use uast_core::{ConceptId, Feature, Morpheme, Span, UPos};

/// One word of the sentence, as the lexicon describes it.
#[derive(Clone)]
pub(super) struct Word {
    /// Index of the catalog [`Lexeme`](uast_core::Lexeme) that produced this reading.
    pub(super) lexeme_index: usize,
    pub(super) form: String,
    pub(super) lemma: String,
    pub(super) upos: UPos,
    pub(super) features: Vec<Feature>,
    pub(super) morphology_features: Vec<Feature>,
    /// The bytes it covers, when it is a whole token.
    pub(super) span: Option<Span>,
    /// The unambiguous semantic concept carried by the matched lexeme, if any.
    pub(super) concept: Option<ConceptId>,
    /// The morphemes a morphological layer read it as, when there was one.
    pub(super) morphemes: Vec<Morpheme>,
}
