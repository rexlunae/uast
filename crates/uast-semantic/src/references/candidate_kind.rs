use crate::Place;

/// What a pointer that may be a reference is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CandidateKind {
    /// The parameter at `index` of its function.
    Parameter { index: usize },
    /// A variable bound once to the address of `place`, a variable of its
    /// function or a part of one at constant indices.
    Local { place: Place },
    /// A variable bound once to what a call of a function that allocates
    /// returned: memory for one value that nothing else reaches.
    Owner,
}
