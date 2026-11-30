use uast_semantic::ValueType;

/// One walk of a value for where its owners lie, kept on the heap with
/// the walks it is part of: the lowering's walk of a type, or of the
/// element of an array on the way, which is walked once for all its
/// elements.
#[derive(Debug)]
pub(crate) struct Walk {
    /// What is left to walk, the next last: each part with where it starts
    /// in the value walked.
    pub(crate) walking: Vec<(ValueType, u64)>,
    /// The offsets of the owners found so far, in the order they lie.
    pub(crate) found: Vec<u64>,
    /// For the walk of an array's element: where the array starts in the
    /// walk it is part of, how many elements it has, and how many bytes
    /// apart they are.
    pub(crate) array: Option<(u64, u64, u64)>,
}
