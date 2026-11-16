/// What one `Return` of a function gives back, as far as owners go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReturnSource {
    /// The owner that is the candidate of this number, whole.
    Owner(usize),
    /// The null pointer.
    Null,
    /// Anything else.
    Other,
}
