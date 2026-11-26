use uast_core::{Feature, UPos};

/// One entry of the phrase table: a lemma in one language and its lemma in
/// another, with what the target word says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Phrase {
    pub(super) from: String,
    pub(super) to: String,
    /// The target's part of speech, when it differs from the source's.
    pub(super) upos: Option<UPos>,
    /// Features the target word carries that the source word did not.
    pub(super) features: Vec<Feature>,
}
