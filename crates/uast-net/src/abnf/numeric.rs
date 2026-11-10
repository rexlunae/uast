use std::ops::Range;

/// What a numeric value (`%x41`, `%x30-39`, `%d13.10`) denotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Numeric {
    /// One character, or several in turn, each with the span of its digits.
    Values(Vec<(u32, Range<usize>)>),
    /// Any character from `first` to `last`.
    Range { first: u32, last: u32 },
}
