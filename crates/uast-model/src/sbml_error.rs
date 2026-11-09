//! Why an SBML document could not be read.

use std::fmt;
use uast_core::TreeError;
use uast_xml::XmlError;

/// Why an SBML document could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SbmlError {
    /// The document is not well-formed XML.
    Xml(XmlError),
    /// The root element is not `sbml`.
    NotSbml { offset: u64 },
    /// The `level` and `version` are missing, or name one this reader does
    /// not read: it reads Level 2 Versions 1 to 5 and Level 3 Versions 1
    /// and 2.
    Unsupported { offset: u64 },
    /// The tree could not be built.
    Tree(TreeError),
}

impl fmt::Display for SbmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(error) => write!(f, "{error}"),
            Self::NotSbml { offset } => {
                write!(f, "the root element at byte {offset} is not sbml")
            }
            Self::Unsupported { offset } => write!(
                f,
                "the SBML level and version at byte {offset} are not Level 2 Versions 1-5 or Level 3 Versions 1-2"
            ),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for SbmlError {}

impl From<XmlError> for SbmlError {
    fn from(error: XmlError) -> Self {
        Self::Xml(error)
    }
}

impl From<TreeError> for SbmlError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
