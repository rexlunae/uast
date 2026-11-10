//! What can go wrong while reading a geospatial container's header.

use std::fmt;
use uast_core::TreeError;

/// Bytes that cannot be read as the header they should begin with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderError {
    /// The magic bytes, or a version this reader does not know.
    BadMagic { expected: &'static str },
    /// The bytes end inside the header.
    Truncated { offset: usize, needed: usize },
    /// A structure inside the header points outside it.
    BadStructure {
        offset: usize,
        expected: &'static str,
    },
    /// The spine refused the tree.
    Tree(TreeError),
}

impl From<TreeError> for HeaderError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for HeaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic { expected } => write!(f, "expected {expected}"),
            Self::Truncated { offset, needed } => {
                write!(f, "{needed} more bytes are needed at {offset}")
            }
            Self::BadStructure { offset, expected } => {
                write!(f, "expected {expected} at {offset}")
            }
            Self::Tree(error) => write!(f, "the tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for HeaderError {}
