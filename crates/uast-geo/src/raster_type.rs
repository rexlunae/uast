//! What a raster coordinate names: a pixel's corner or its centre.

use serde::{Deserialize, Serialize};

/// GeoTIFF's `GTRasterTypeGeoKey`: whether the point (0, 0) is the corner of
/// the first pixel (`PixelIsArea`, the default) or its centre (`PixelIsPoint`).
/// Half a pixel of disagreement here is the most common georeferencing error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RasterType {
    PixelIsArea,
    PixelIsPoint,
}

impl RasterType {
    /// The type a key value names.
    pub const fn of_code(code: u16) -> Option<Self> {
        match code {
            1 => Some(Self::PixelIsArea),
            2 => Some(Self::PixelIsPoint),
            _ => None,
        }
    }
}
