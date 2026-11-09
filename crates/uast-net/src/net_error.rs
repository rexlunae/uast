use std::fmt;
use uast_core::TreeError;

/// Why a unit could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    /// The unit ends before a field it needs: `needed` bytes at `offset`, of `available`.
    Truncated {
        /// The offset within the unit the read started at.
        offset: usize,
        /// How many bytes the read needed.
        needed: usize,
        /// How many bytes the unit has.
        available: usize,
    },
    /// The bytes break a rule of the protocol.
    Malformed(String),
    /// Units nest deeper than the reader follows: a tunnel inside a tunnel, many times.
    TooDeep,
    /// The tree could not be assembled.
    Tree(TreeError),
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated {
                offset,
                needed,
                available,
            } => write!(
                f,
                "truncated: {needed} bytes needed at offset {offset}, {available} available"
            ),
            Self::Malformed(message) => write!(f, "malformed: {message}"),
            Self::TooDeep => f.write_str("units nest too deeply"),
            Self::Tree(error) => write!(f, "tree: {error:?}"),
        }
    }
}

impl std::error::Error for NetError {}

impl From<TreeError> for NetError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
