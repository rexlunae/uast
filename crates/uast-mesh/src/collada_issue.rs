//! A rule a COLLADA document breaks without being unreadable.

use serde::{Deserialize, Serialize};

/// A rule a COLLADA document breaks. The document is still read, and the
/// node the issue is about carries a verdict where one applies. Offsets are
/// bytes from the start of the document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColladaIssue {
    /// A second element with an `id` an earlier one has.
    DuplicateId { offset: u64, id: String },
    /// A `#id` reference to no element of the document.
    DanglingReference { offset: u64, id: String },
    /// A declared `count` that the values do not bear out: an array with
    /// another number of values, an accessor reading past its array, a
    /// primitive whose `<p>` or `vcount` holds another number of indices.
    CountMismatch { offset: u64 },
    /// An index past the end of the source an input reads.
    IndexOutOfRange { offset: u64, index: u64 },
    /// A value COLLADA does not allow there: a count or index that is not a
    /// whole number, an unknown `up_axis`, a `meter` that is not positive.
    InvalidValue { offset: u64 },
}

impl ColladaIssue {
    /// Where in the document the issue is, in bytes.
    pub fn offset(&self) -> u64 {
        match self {
            Self::DuplicateId { offset, .. }
            | Self::DanglingReference { offset, .. }
            | Self::CountMismatch { offset }
            | Self::IndexOutOfRange { offset, .. }
            | Self::InvalidValue { offset } => *offset,
        }
    }
}
