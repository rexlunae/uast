//! What can go wrong while reading a shapefile's parts.

use std::fmt;
use uast_core::TreeError;

/// Bytes that cannot be read as a `.shp`, `.shx` or `.dbf` file.
///
/// Only structure is refused: a record whose geometry breaks a rule, a box that
/// does not bound its shapes, or a length that disagrees with the file is kept,
/// with the verdict beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapefileError {
    /// The bytes end inside a structure.
    Truncated { offset: usize, needed: usize },
    /// A header field that is not what the format fixes there.
    BadHeader {
        offset: usize,
        expected: &'static str,
    },
    /// A shape type code that names no shape type.
    BadShapeType { offset: usize, code: i32 },
    /// A record whose own structure is broken, such as a part index past the
    /// end of its positions.
    BadRecord {
        offset: usize,
        expected: &'static str,
    },
    /// The spine refused the tree.
    Tree(TreeError),
}

impl From<TreeError> for ShapefileError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for ShapefileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { offset, needed } => {
                write!(f, "{needed} more bytes are needed at {offset}")
            }
            Self::BadHeader { offset, expected } => write!(f, "expected {expected} at {offset}"),
            Self::BadShapeType { offset, code } => {
                write!(f, "shape type {code} at {offset} names no shape")
            }
            Self::BadRecord { offset, expected } => {
                write!(f, "the record at {offset} is broken: expected {expected}")
            }
            Self::Tree(error) => write!(f, "the tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for ShapefileError {}
