use std::fmt;
use uast_core::TreeError;

/// Why an assembly source could not be read into a tree.
///
/// Malformed statements are not errors: they become `Error` nodes in the tree and the
/// read goes on, as the other readers do. What remains is a source too large for a
/// tree's spans, or a tree the builder refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AsmError {
    /// The tree builder refused the tree.
    Tree(TreeError),
}

impl fmt::Display for AsmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tree(error) => write!(f, "the assembly tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for AsmError {}

impl From<TreeError> for AsmError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
