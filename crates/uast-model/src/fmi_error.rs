//! Why a model description could not be read.

use std::fmt;
use uast_core::TreeError;
use uast_xml::XmlError;

/// Why a model description could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FmiError {
    /// The document is not well-formed XML.
    Xml(XmlError),
    /// The root element is not `fmiModelDescription`.
    NotFmi { offset: u64 },
    /// The `fmiVersion` is missing, or names a version this reader does not
    /// read (FMI 1.0 among them).
    Unsupported { offset: u64 },
    /// The tree could not be built.
    Tree(TreeError),
}

impl fmt::Display for FmiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(error) => write!(f, "{error}"),
            Self::NotFmi { offset } => write!(
                f,
                "the root element at byte {offset} is not fmiModelDescription"
            ),
            Self::Unsupported { offset } => {
                write!(f, "the fmiVersion at byte {offset} is not 2.0 or 3.0")
            }
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for FmiError {}

impl From<XmlError> for FmiError {
    fn from(error: XmlError) -> Self {
        Self::Xml(error)
    }
}

impl From<TreeError> for FmiError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
