//! The kinds of tokenizer difference a report counts separately.

/// The kinds the report lists separately, so a flood of one does not hide the others.
#[derive(Clone, Copy)]
pub(crate) enum DifferenceKind {
    Vocabulary,
    Token,
    Special,
    Merge,
    Score,
}
