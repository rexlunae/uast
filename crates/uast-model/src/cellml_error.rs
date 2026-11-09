//! Why a CellML document could not be read.

use std::fmt;
use uast_core::TreeError;
use uast_xml::XmlError;

/// Why a CellML document could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellmlError {
    /// The document is not well-formed XML.
    Xml(XmlError),
    /// The root element is not a `model`.
    NotCellml { offset: u64 },
    /// The root `model` is not in the namespace of CellML 1.0, 1.1 or 2.0.
    Unsupported { offset: u64 },
    /// The tree could not be built.
    Tree(TreeError),
}

impl fmt::Display for CellmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(error) => write!(f, "{error}"),
            Self::NotCellml { offset } => {
                write!(f, "the root element at byte {offset} is not a CellML model")
            }
            Self::Unsupported { offset } => write!(
                f,
                "the model at byte {offset} is not in the CellML 1.0, 1.1 or 2.0 namespace"
            ),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for CellmlError {}

impl From<XmlError> for CellmlError {
    fn from(error: XmlError) -> Self {
        Self::Xml(error)
    }
}

impl From<TreeError> for CellmlError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
