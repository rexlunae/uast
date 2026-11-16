use crate::Place;

/// What a pointer that may be a reference is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CandidateKind {
    /// The parameter at `index` of its function.
    Parameter { index: usize },
    /// A variable bound once to the address of `place`, a variable of its
    /// function or a part of one at constant indices.
    Local { place: Place },
    /// A variable bound once to memory for one value that nothing else
    /// reaches: what a call of a function that allocates returned, or
    /// what a call of `giver`, a function of the program that returns such
    /// a variable of its own, did.
    Owner { giver: Option<String> },
}

impl CandidateKind {
    pub(crate) fn is_owner(&self) -> bool {
        matches!(self, CandidateKind::Owner { .. })
    }
}
