use uast_core::{Feature, UPos};

/// One lexicon word the lattice can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    /// The form as it is written: 山体, or である for the copula's verb.
    pub(super) form: String,
    pub(super) lemma: String,
    pub(super) upos: UPos,
    /// What the form adds to its lemma: である is *ある* with `Tense=Pres`.
    pub(super) features: Vec<Feature>,
}
