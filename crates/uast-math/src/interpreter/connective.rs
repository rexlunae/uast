//! What a word between parts of a formula does.

/// What a word between parts of a formula does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Connective {
    Separator,
    Logical,
}
