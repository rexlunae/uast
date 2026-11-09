//! Why a CAD file could not be read at all.

use uast_core::TreeError;

/// A STEP or IGES file that cannot be read. A file that can be read but
/// breaks a rule is read, with a [`crate::CadIssue`] for each rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CadError {
    /// The file does not open with `ISO-10303-21;`.
    NotStep,
    /// The file has no IGES start or global line where one must be.
    NotIges,
    /// Something the grammar does not allow where it is.
    Unexpected { offset: usize },
    /// A string, binary, comment or resource that is never closed, or a
    /// file that ends before `END-ISO-10303-21;`.
    Unterminated { offset: usize },
    /// An IGES file in the compressed or binary form, which this reader
    /// does not read.
    UnsupportedIges { offset: usize },
    /// The tree could not be built.
    Tree(TreeError),
}

impl From<TreeError> for CadError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl std::fmt::Display for CadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotStep => write!(f, "not a STEP file: no ISO-10303-21; at the start"),
            Self::NotIges => write!(f, "not an IGES file"),
            Self::Unexpected { offset } => write!(f, "unexpected input at byte {offset}"),
            Self::Unterminated { offset } => write!(f, "unterminated input from byte {offset}"),
            Self::UnsupportedIges { offset } => {
                write!(f, "compressed or binary IGES at byte {offset}")
            }
            Self::Tree(error) => write!(f, "tree: {error}"),
        }
    }
}

impl std::error::Error for CadError {}
