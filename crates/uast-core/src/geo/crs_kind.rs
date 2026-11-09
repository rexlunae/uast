//! What a coordinate reference system's coordinates measure.

use serde::{Deserialize, Serialize};

/// The kind of a coordinate reference system, which says what its ordinates are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CrsKind {
    /// Two angles on an ellipsoid: latitude and longitude.
    Geographic2D,
    /// Two angles and an ellipsoidal height.
    Geographic3D,
    /// Cartesian x, y, z from the earth's centre.
    Geocentric,
    /// Easting and northing on a map projection.
    Projected,
    /// A height or depth alone.
    Vertical,
    /// A horizontal system and a vertical one together.
    Compound,
}

impl CrsKind {
    /// Whether the ordinates are angles, so a box may cross the antimeridian.
    pub const fn is_geographic(self) -> bool {
        matches!(self, Self::Geographic2D | Self::Geographic3D)
    }
}
