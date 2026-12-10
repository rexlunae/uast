use uast_core::{Feature, Morpheme, Span, UPos};

/// One word of the sentence, as the lexicon describes it.
pub(super) struct Word {
    pub(super) form: String,
    pub(super) lemma: String,
    pub(super) upos: UPos,
    pub(super) features: Vec<Feature>,
    pub(super) morphology_features: Vec<Feature>,
    /// The bytes it covers, when it is a whole token.
    pub(super) span: Option<Span>,
    /// The morphemes a morphological layer read it as, when there was one.
    pub(super) morphemes: Vec<Morpheme>,
}
