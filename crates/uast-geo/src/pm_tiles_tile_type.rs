//! What a PMTiles archive's tiles are.

use serde::{Deserialize, Serialize};

/// A tile type a PMTiles header names; code 0, "unknown", names none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PmTilesTileType {
    Mvt,
    Png,
    Jpeg,
    Webp,
    Avif,
}

impl PmTilesTileType {
    /// The tile type a code names.
    pub const fn of_code(code: u8) -> Option<Self> {
        Some(match code {
            1 => Self::Mvt,
            2 => Self::Png,
            3 => Self::Jpeg,
            4 => Self::Webp,
            5 => Self::Avif,
            _ => return None,
        })
    }

    /// The tile type's name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mvt => "mvt",
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Webp => "webp",
            Self::Avif => "avif",
        }
    }
}
