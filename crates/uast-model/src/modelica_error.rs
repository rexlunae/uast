//! Why Modelica source could not be read at all.

use uast_core::TreeError;

/// Modelica source that cannot be read. Source that can be read but breaks
/// a rule is read, with a [`crate::ModelIssue`] for each rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelicaError {
    /// Something the grammar does not allow where it is, or the end of the
    /// source where more must follow.
    Unexpected { offset: usize },
    /// A string, quoted identifier or comment that is never closed.
    Unterminated { offset: usize },
    /// The tree could not be built.
    Tree(TreeError),
}

impl From<TreeError> for ModelicaError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl std::fmt::Display for ModelicaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unexpected { offset } => write!(f, "unexpected input at byte {offset}"),
            Self::Unterminated { offset } => write!(f, "unterminated input from byte {offset}"),
            Self::Tree(error) => write!(f, "tree: {error}"),
        }
    }
}

impl std::error::Error for ModelicaError {}
