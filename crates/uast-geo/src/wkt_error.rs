//! What can go wrong while reading well-known text.

use std::fmt;
use uast_core::{CoordinateDimension, TreeError};

/// Text that cannot be read as a WKT or EWKT geometry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WktError {
    /// The text ends where more is needed.
    UnexpectedEnd { expected: &'static str },
    /// Something other than what the grammar allows here.
    Unexpected {
        offset: usize,
        expected: &'static str,
    },
    /// A number does not fit a double.
    BadNumber { offset: usize },
    /// A member's dimension keyword contradicts its collection's, or a glued
    /// EWKT tag (`POINTM`) contradicts the keyword after it.
    DimensionConflict {
        offset: usize,
        declared: CoordinateDimension,
        found: CoordinateDimension,
    },
    /// A position has a different number of ordinates from its geometry.
    DimensionMismatch {
        offset: usize,
        expected: usize,
        found: usize,
    },
    /// Text follows the geometry.
    TrailingContent { offset: usize },
    /// Geometries nest deeper than this reader follows.
    DepthLimit { depth: usize },
    /// The spine refused the tree.
    Tree(TreeError),
}

impl From<TreeError> for WktError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for WktError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEnd { expected } => {
                write!(f, "the text ends where {expected} is needed")
            }
            Self::Unexpected { offset, expected } => write!(f, "expected {expected} at {offset}"),
            Self::BadNumber { offset } => write!(f, "the number at {offset} is not a double"),
            Self::DimensionConflict {
                offset,
                declared,
                found,
            } => write!(
                f,
                "the dimension at {offset} is {found:?}, but {declared:?} was declared"
            ),
            Self::DimensionMismatch {
                offset,
                expected,
                found,
            } => write!(
                f,
                "the position at {offset} has {found} ordinates where {expected} are needed"
            ),
            Self::TrailingContent { offset } => write!(f, "text follows the geometry at {offset}"),
            Self::DepthLimit { depth } => write!(f, "geometries nest deeper than {depth}"),
            Self::Tree(error) => write!(f, "the tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for WktError {}
