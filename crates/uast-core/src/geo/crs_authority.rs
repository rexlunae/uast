//! Who assigns a coordinate reference system its code.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The register a CRS code belongs to.
///
/// The well-known registers are variants; any other is kept by name, because
/// registers are open (a national mapping agency may run its own).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CrsAuthority {
    /// The EPSG Geodetic Parameter Dataset: `EPSG:4326`.
    Epsg,
    /// The OGC's own codes: `OGC:CRS84`, longitude–latitude WGS 84.
    Ogc,
    /// Esri's codes for systems EPSG lacks: `ESRI:54009`, Mollweide.
    Esri,
    /// The IAU's codes for other bodies: `IAU:49900`, Mars.
    Iau,
    /// Any other register, by the name it writes, upper-cased.
    Other(String),
}

impl CrsAuthority {
    /// The register a name names. Names ignore case, as every spelling of a CRS
    /// reference does.
    pub fn of_name(name: &str) -> Option<Self> {
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return None;
        }
        Some(match name.to_ascii_uppercase().as_str() {
            "EPSG" => Self::Epsg,
            "OGC" => Self::Ogc,
            "ESRI" => Self::Esri,
            "IAU" | "IAU_2015" | "IAU2000" => Self::Iau,
            other => Self::Other(other.to_string()),
        })
    }

    /// The name, as the `AUTHORITY:CODE` form writes it.
    pub fn name(&self) -> &str {
        match self {
            Self::Epsg => "EPSG",
            Self::Ogc => "OGC",
            Self::Esri => "ESRI",
            Self::Iau => "IAU",
            Self::Other(name) => name,
        }
    }
}

impl fmt::Display for CrsAuthority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
