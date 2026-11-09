//! What can go wrong while reading well-known binary.

use std::fmt;
use uast_core::TreeError;

/// Bytes that cannot be read as a WKB, EWKB or GeoPackage geometry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WkbError {
    /// The bytes end inside a structure.
    Truncated { offset: usize, needed: usize },
    /// A byte-order byte other than 0 (big) or 1 (little).
    BadByteOrder { offset: usize, byte: u8 },
    /// A type code that names no geometry.
    BadType { offset: usize, code: u32 },
    /// A member whose kind its collection does not allow.
    BadMember {
        offset: usize,
        expected: &'static str,
    },
    /// A GeoPackage blob without its `GP` magic, or with an envelope code that
    /// names no envelope.
    BadHeader {
        offset: usize,
        expected: &'static str,
    },
    /// Bytes follow the geometry.
    TrailingBytes { offset: usize },
    /// Geometries nest deeper than this reader follows.
    DepthLimit { depth: usize },
    /// The spine refused the tree.
    Tree(TreeError),
}

impl From<TreeError> for WkbError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for WkbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { offset, needed } => {
                write!(f, "{needed} more bytes are needed at {offset}")
            }
            Self::BadByteOrder { offset, byte } => {
                write!(f, "byte {byte:#04x} at {offset} is not a byte order")
            }
            Self::BadType { offset, code } => {
                write!(f, "type code {code:#x} at {offset} names no geometry")
            }
            Self::BadMember { offset, expected } => {
                write!(f, "the member at {offset} is not {expected}")
            }
            Self::BadHeader { offset, expected } => write!(f, "expected {expected} at {offset}"),
            Self::TrailingBytes { offset } => write!(f, "bytes follow the geometry at {offset}"),
            Self::DepthLimit { depth } => write!(f, "geometries nest deeper than {depth}"),
            Self::Tree(error) => write!(f, "the tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for WkbError {}
