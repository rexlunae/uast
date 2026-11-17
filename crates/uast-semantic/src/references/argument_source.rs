use crate::ValueType;

/// Where the argument of a call comes from, as far as references go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArgumentSource {
    /// The address `offset` bytes on from the candidate numbered `candidate`.
    Candidate { candidate: usize, offset: u64 },
    /// What a field that owns a `target`, or nothing, holds.
    Kept { target: ValueType },
    /// The address of the constant text numbered `constant`.
    Constant { constant: usize },
    /// The null pointer.
    Null,
    /// Any other value.
    Other,
}
