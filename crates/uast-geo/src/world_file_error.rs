//! What can go wrong while reading a world file.

use std::fmt;
use uast_core::TreeError;

/// Text that is not a world file's six numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldFileError {
    /// A word that is not a number.
    BadNumber { offset: usize },
    /// Other than six numbers.
    NotSixNumbers { found: usize },
    /// The spine refused the tree.
    Tree(TreeError),
}

impl From<TreeError> for WorldFileError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for WorldFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadNumber { offset } => write!(f, "the text at {offset} is not a number"),
            Self::NotSixNumbers { found } => write!(f, "a world file has 6 numbers, not {found}"),
            Self::Tree(error) => write!(f, "the tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for WorldFileError {}
