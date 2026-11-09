//! How a GeoParquet column's edges run between vertices.

use serde::{Deserialize, Serialize};

/// A GeoParquet column's `edges`: straight in the CRS's plane (the default), or
/// great-circle arcs on the sphere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeoParquetEdges {
    Planar,
    Spherical,
}

impl GeoParquetEdges {
    /// The edges a metadata `edges` value names.
    pub fn of_name(name: &str) -> Option<Self> {
        match name {
            "planar" => Some(Self::Planar),
            "spherical" => Some(Self::Spherical),
            _ => None,
        }
    }

    /// The name as the metadata writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Planar => "planar",
            Self::Spherical => "spherical",
        }
    }
}
