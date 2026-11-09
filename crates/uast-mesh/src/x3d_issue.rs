//! A rule an X3D scene breaks without being unreadable.

use serde::{Deserialize, Serialize};

/// A rule an X3D scene breaks. The scene is still read, and the node the
/// issue is about carries a verdict where one applies. Offsets are bytes
/// from the start of the document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum X3dIssue {
    /// A second node defined under a name an earlier one in its scope has.
    DuplicateDef { offset: u64, name: String },
    /// A `USE`, or a `ROUTE`'s node, naming no node defined in its scope;
    /// a `USE` must follow the `DEF`.
    UndefinedUse { offset: u64, name: String },
    /// A `USE` on a node of another type than the one its name defines.
    UseTypeMismatch { offset: u64, name: String },
    /// An index past the end of the node it indexes, or below `-1`.
    IndexOutOfRange { offset: u64, index: i64 },
    /// A colour, normal or texture-coordinate index list shorter than the
    /// faces or vertices it gives values to, or, per vertex, with its `-1`s
    /// where `coordIndex` has none.
    IndexCountMismatch { offset: u64 },
    /// A field value that is not of its type: a number that is not one, a
    /// point list that is not whole triples.
    InvalidValue { offset: u64 },
}

impl X3dIssue {
    /// Where in the document the issue is, in bytes.
    pub fn offset(&self) -> u64 {
        match self {
            Self::DuplicateDef { offset, .. }
            | Self::UndefinedUse { offset, .. }
            | Self::UseTypeMismatch { offset, .. }
            | Self::IndexOutOfRange { offset, .. }
            | Self::IndexCountMismatch { offset }
            | Self::InvalidValue { offset } => *offset,
        }
    }
}
