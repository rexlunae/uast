//! What can go wrong while reading KML, GPX or GML.

use std::fmt;
use uast_core::TreeError;
use uast_xml::XmlError;

/// A document that cannot be read as the geometry vocabulary asked for.
///
/// As elsewhere, only structure is refused: coordinates that are not numbers,
/// or a geometry missing the element that holds them. A ring that is not
/// closed or a GPX latitude out of range is read, with a verdict beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeoXmlError {
    /// The text is not well-formed XML.
    Xml(XmlError),
    /// The root element is not the one the format has.
    WrongRoot { expected: &'static str },
    /// A geometry element lacks the child that holds its coordinates.
    MissingElement { offset: u64, element: &'static str },
    /// Coordinates that are not numbers, or not whole tuples.
    BadCoordinates { offset: u64 },
    /// The spine refused the tree.
    Tree(TreeError),
}

impl From<XmlError> for GeoXmlError {
    fn from(error: XmlError) -> Self {
        Self::Xml(error)
    }
}

impl From<TreeError> for GeoXmlError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for GeoXmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(error) => write!(f, "not XML: {error}"),
            Self::WrongRoot { expected } => write!(f, "the root element is not {expected}"),
            Self::MissingElement { offset, element } => {
                write!(f, "the element at {offset} has no {element}")
            }
            Self::BadCoordinates { offset } => {
                write!(
                    f,
                    "the coordinates at {offset} are not whole tuples of numbers"
                )
            }
            Self::Tree(error) => write!(f, "the tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for GeoXmlError {}
