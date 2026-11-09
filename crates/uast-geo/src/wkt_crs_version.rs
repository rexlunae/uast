//! Which WKT a coordinate reference system is written in.

use serde::{Deserialize, Serialize};

/// The dialect of a CRS in well-known text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WktCrsVersion {
    /// OGC 01-009 (and the Simple Features 99-049 subset): `GEOGCS`, `PROJCS`,
    /// `AUTHORITY`.
    Wkt1,
    /// The ESRI flavour of WKT 1 that a shapefile's `.prj` usually holds:
    /// `GCS_` and `D_` names, no `AUTHORITY`, and no `AXIS`.
    Wkt1Esri,
    /// ISO 19162 / OGC 18-010: `GEOGCRS`, `PROJCRS`, `ID`, `CS` and explicit axes.
    Wkt2,
}

impl WktCrsVersion {
    /// The name, for the `version` attribute.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Wkt1 => "1",
            Self::Wkt1Esri => "1-esri",
            Self::Wkt2 => "2",
        }
    }
}
