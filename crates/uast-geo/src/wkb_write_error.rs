//! Why a geometry cannot be written as well-known binary.

use std::fmt;

/// A geometry of the model that WKB has no encoding for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WkbWriteError {
    /// The positions of one geometry (not a collection, whose members each
    /// carry a type code of their own) have different dimensions, which its one
    /// type code cannot declare.
    MixedDimensions,
    /// A point whose every ordinate is NaN: WKB writes the empty point that
    /// way, so the point would read back as empty.
    NanPoint,
    /// Geometries nested deeper than [`crate::WkbParser`] reads.
    DepthLimit { depth: usize },
}

impl fmt::Display for WkbWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MixedDimensions => write!(f, "the positions have different dimensions"),
            Self::NanPoint => write!(f, "a point of NaNs would read back as the empty point"),
            Self::DepthLimit { depth } => {
                write!(f, "geometries nest more than {depth} levels deep")
            }
        }
    }
}

impl std::error::Error for WkbWriteError {}
