//! A rule a 3MF model breaks without being unreadable.

use serde::{Deserialize, Serialize};

/// A rule a 3MF model breaks. The model is still read, and the node the
/// issue is about carries a verdict where one applies. Offsets are bytes
/// from the start of the model part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThreeMfIssue {
    /// A second object with an id an earlier one has.
    DuplicateId { offset: u64, id: u64 },
    /// A component or build item names an object the model does not define,
    /// or one defined after it.
    DanglingReference { offset: u64, id: u64 },
    /// A triangle names vertex `index` of a mesh with fewer.
    VertexIndexOutOfRange { offset: u64, index: u64 },
    /// A triangle names the same vertex twice.
    DegenerateTriangle { offset: u64 },
    /// An attribute holds a value 3MF does not allow there: a coordinate
    /// that is not a number, a transform without twelve, an unknown unit.
    InvalidValue { offset: u64 },
}

impl ThreeMfIssue {
    /// Where in the model part the issue is, in bytes.
    pub fn offset(&self) -> u64 {
        match self {
            Self::DuplicateId { offset, .. }
            | Self::DanglingReference { offset, .. }
            | Self::VertexIndexOutOfRange { offset, .. }
            | Self::DegenerateTriangle { offset }
            | Self::InvalidValue { offset } => *offset,
        }
    }
}
