//! What can go wrong while reading GeoJSON.

use std::fmt;
use uast_core::TreeError;
use uast_json::JsonError;

/// A document that cannot be read as GeoJSON.
///
/// Only structure is refused: a geometry whose coordinates do not have its kind's
/// shape cannot be a value of the model. A geometry that has the shape and breaks
/// a rule of the model — an open ring, a ring wound the wrong way — is read, and
/// the issue is reported beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeoJsonError {
    /// The text is not JSON.
    Json(JsonError),
    /// The top-level value is not a GeoJSON object: not an object, or one whose
    /// `type` is missing or names nothing GeoJSON defines.
    NotGeoJson { offset: u64 },
    /// A GeoJSON object lacks a member its type requires.
    MissingMember { offset: u64, member: &'static str },
    /// A member's value does not have the shape its type requires.
    BadShape { offset: u64, expected: &'static str },
    /// A number in a position does not fit a double.
    BadNumber { offset: u64 },
    /// The spine refused the tree.
    Tree(TreeError),
}

impl From<JsonError> for GeoJsonError {
    fn from(error: JsonError) -> Self {
        Self::Json(error)
    }
}

impl From<TreeError> for GeoJsonError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for GeoJsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(f, "not JSON: {error}"),
            Self::NotGeoJson { offset } => {
                write!(f, "the value at {offset} is not a GeoJSON object")
            }
            Self::MissingMember { offset, member } => {
                write!(f, "the object at {offset} has no {member:?} member")
            }
            Self::BadShape { offset, expected } => {
                write!(f, "the value at {offset} is not {expected}")
            }
            Self::BadNumber { offset } => write!(f, "the number at {offset} is not a double"),
            Self::Tree(error) => write!(f, "the tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for GeoJsonError {}
