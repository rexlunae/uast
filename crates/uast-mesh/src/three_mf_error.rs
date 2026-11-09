//! Why a 3MF package could not be read.

use std::fmt;

use uast_core::TreeError;
use uast_xml::XmlError;

/// Why a 3MF package could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreeMfError {
    /// The bytes are not a zip archive.
    NotZip,
    /// A zip record at `offset` is cut short or does not check out.
    Corrupt { offset: usize },
    /// A zip feature this reader does not read.
    Unsupported { what: &'static str },
    /// A part declares `size` uncompressed bytes, more than the 256 MiB a
    /// part may hold.
    TooLarge { size: u64 },
    /// No part is the package's 3D model.
    MissingModel,
    /// The model part is not UTF-8.
    NotUtf8,
    /// The model part is not well-formed XML.
    Xml(XmlError),
    /// The model part's root is not a 3MF `model`.
    NotModel,
    /// The tree could not be built.
    Tree(TreeError),
}

impl From<XmlError> for ThreeMfError {
    fn from(error: XmlError) -> Self {
        Self::Xml(error)
    }
}

impl From<TreeError> for ThreeMfError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for ThreeMfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotZip => f.write_str("not a zip archive"),
            Self::Corrupt { offset } => write!(f, "corrupt zip record at byte {offset}"),
            Self::Unsupported { what } => write!(f, "unsupported zip feature: {what}"),
            Self::TooLarge { size } => write!(f, "a part of {size} bytes is too large"),
            Self::MissingModel => f.write_str("no 3D model part in the package"),
            Self::NotUtf8 => f.write_str("the model part is not UTF-8"),
            Self::Xml(error) => write!(f, "model part: {error:?}"),
            Self::NotModel => f.write_str("the model part's root is not a 3MF model"),
            Self::Tree(error) => write!(f, "tree: {error}"),
        }
    }
}

impl std::error::Error for ThreeMfError {}
