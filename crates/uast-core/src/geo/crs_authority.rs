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
    /// The IAU's 2015 register of codes for other bodies: `IAU_2015:49900`,
    /// Mars, as PROJ names it. The older `IAU2000` register numbers some of the
    /// same bodies differently, so it stays a register of its own (`Other`).
    Iau,
    /// Any other register, by the name it writes, upper-cased. A `CrsId` made
    /// with a name one of the other variants covers takes that variant instead.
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
            "IAU_2015" => Self::Iau,
            other => Self::Other(other.to_string()),
        })
    }

    /// The name, as the `AUTHORITY:CODE` form writes it.
    pub fn name(&self) -> &str {
        match self {
            Self::Epsg => "EPSG",
            Self::Ogc => "OGC",
            Self::Esri => "ESRI",
            Self::Iau => "IAU_2015",
            Self::Other(name) => name,
        }
    }
}

impl fmt::Display for CrsAuthority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
