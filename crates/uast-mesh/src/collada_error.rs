//! Why a COLLADA document could not be read.

use std::fmt;

use uast_core::TreeError;
use uast_xml::XmlError;

/// Why a COLLADA document could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColladaError {
    /// The document is not well-formed XML.
    Xml(XmlError),
    /// The root is not a `COLLADA` element of COLLADA 1.4 or 1.5.
    NotCollada,
    /// The tree could not be built.
    Tree(TreeError),
}

impl From<XmlError> for ColladaError {
    fn from(error: XmlError) -> Self {
        Self::Xml(error)
    }
}

impl From<TreeError> for ColladaError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for ColladaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(error) => write!(f, "xml: {error:?}"),
            Self::NotCollada => f.write_str("the root is not a COLLADA element"),
            Self::Tree(error) => write!(f, "tree: {error}"),
        }
    }
}

impl std::error::Error for ColladaError {}
