use crate::Expression;

/// An address that is an element of a run: a candidate's address, plus an
/// index times a number of bytes, plus a constant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Indexed {
    /// The candidate whose address it starts from.
    pub(crate) candidate: usize,
    /// How many bytes each step of the index moves it by.
    pub(crate) scale: u64,
    /// The index, a fixed integer.
    pub(crate) index: Expression,
    /// How many bytes on from the element that is.
    pub(crate) offset: u64,
}
