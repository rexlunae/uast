//! Why a robot description could not be read.

use std::fmt;
use uast_core::TreeError;
use uast_xml::XmlError;

use crate::RobotFormat;

/// Why a URDF, SDFormat or MJCF document could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RobotError {
    /// The document is not well-formed XML.
    Xml(XmlError),
    /// The root element is not the one the format has.
    WrongRoot { offset: u64, format: RobotFormat },
    /// The tree could not be built.
    Tree(TreeError),
}

impl fmt::Display for RobotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(error) => write!(f, "{error}"),
            Self::WrongRoot { offset, format } => write!(
                f,
                "the root element at byte {offset} is not {}, so this is not {}",
                format.root(),
                format.name()
            ),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RobotError {}

impl From<XmlError> for RobotError {
    fn from(error: XmlError) -> Self {
        Self::Xml(error)
    }
}

impl From<TreeError> for RobotError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
