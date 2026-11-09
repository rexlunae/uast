//! What can go wrong while reading a TIFF's structure.

use std::fmt;
use uast_core::TreeError;

/// Bytes that cannot be read as a TIFF file's header and directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TiffError {
    /// Neither `II` nor `MM`, or a version other than 42 (TIFF) or 43 (BigTIFF).
    BadHeader {
        offset: usize,
        expected: &'static str,
    },
    /// A directory, or an entry's values, that runs past the end of the file.
    Truncated { offset: u64, needed: u64 },
    /// More directories than this reader follows, or a chain that loops.
    DirectoryLoop { offset: u64 },
    /// The spine refused the tree.
    Tree(TreeError),
}

impl From<TreeError> for TiffError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for TiffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadHeader { offset, expected } => write!(f, "expected {expected} at {offset}"),
            Self::Truncated { offset, needed } => {
                write!(f, "{needed} more bytes are needed at {offset}")
            }
            Self::DirectoryLoop { offset } => {
                write!(
                    f,
                    "the directory chain returns to {offset} or runs too long"
                )
            }
            Self::Tree(error) => write!(f, "the tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for TiffError {}
