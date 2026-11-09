//! What can go wrong while reading a CRS in well-known text.

use std::fmt;
use uast_core::TreeError;

/// Text that cannot be read as a WKT coordinate reference system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WktCrsError {
    /// The text ends where more is needed.
    UnexpectedEnd { expected: &'static str },
    /// Something other than what the grammar allows here.
    Unexpected {
        offset: usize,
        expected: &'static str,
    },
    /// A quoted text that never closes.
    UnterminatedString { offset: usize },
    /// Text follows the CRS.
    TrailingContent { offset: usize },
    /// Elements nest deeper than this reader follows.
    DepthLimit { depth: usize },
    /// The spine refused the tree.
    Tree(TreeError),
}

impl From<TreeError> for WktCrsError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for WktCrsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEnd { expected } => write!(f, "the text ends; expected {expected}"),
            Self::Unexpected { offset, expected } => write!(f, "expected {expected} at {offset}"),
            Self::UnterminatedString { offset } => {
                write!(f, "the quoted text at {offset} never closes")
            }
            Self::TrailingContent { offset } => write!(f, "text follows the CRS at {offset}"),
            Self::DepthLimit { depth } => write!(f, "elements nest deeper than {depth}"),
            Self::Tree(error) => write!(f, "the tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for WktCrsError {}
