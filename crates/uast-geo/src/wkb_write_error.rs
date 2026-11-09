//! Why a geometry cannot be written as well-known binary.

use std::fmt;

/// A geometry of the model that WKB has no encoding for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WkbWriteError {
    /// The positions of one geometry (not a collection, whose members each
    /// carry a type code of their own) have different dimensions, which its one
    /// type code cannot declare.
    MixedDimensions,
}

impl fmt::Display for WkbWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MixedDimensions => write!(f, "the positions have different dimensions"),
        }
    }
}

impl std::error::Error for WkbWriteError {}
