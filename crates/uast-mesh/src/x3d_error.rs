//! Why an X3D document could not be read.

use std::fmt;

use uast_core::TreeError;
use uast_xml::XmlError;

/// Why an X3D document could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum X3dError {
    /// The document is not well-formed XML.
    Xml(XmlError),
    /// The root is not an `X3D` element.
    NotX3d,
    /// The tree could not be built.
    Tree(TreeError),
}

impl From<XmlError> for X3dError {
    fn from(error: XmlError) -> Self {
        Self::Xml(error)
    }
}

impl From<TreeError> for X3dError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for X3dError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(error) => write!(f, "xml: {error:?}"),
            Self::NotX3d => f.write_str("the root is not an X3D element"),
            Self::Tree(error) => write!(f, "tree: {error}"),
        }
    }
}

impl std::error::Error for X3dError {}
