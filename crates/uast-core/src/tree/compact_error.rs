use std::fmt;

/// Why a [`CompactTree`](super::CompactTree) is not a projection of a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompactError {
    /// The compact node at this pre-order position has no counterpart in
    /// the tree, in order, under its compact parent's counterpart.
    Unmatched { node: usize },
    /// A source-text attribute could not be recovered: no source was given,
    /// or the span is outside it.
    MissingSource { node: usize },
}

impl fmt::Display for CompactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmatched { node } => {
                write!(f, "compact node {node} does not project from the tree")
            }
            Self::MissingSource { node } => {
                write!(
                    f,
                    "compact node {node} needs source text that was not given"
                )
            }
        }
    }
}

impl std::error::Error for CompactError {}
