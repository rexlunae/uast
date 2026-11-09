//! Why a geometry cannot be written as well-known text.

use std::fmt;

/// A geometry of the model that WKT has no spelling for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WktWriteError {
    /// An ordinate is NaN or infinite; WKT numbers are finite.
    NotFinite,
    /// The positions of one geometry (not a collection of tagged members) have
    /// different dimensions, which one dimension keyword cannot declare.
    MixedDimensions,
}

impl fmt::Display for WktWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFinite => write!(f, "an ordinate is not a finite number"),
            Self::MixedDimensions => write!(f, "the positions have different dimensions"),
        }
    }
}

impl std::error::Error for WktWriteError {}
