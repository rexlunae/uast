//! How a PMTiles archive compresses its directories or its tiles.

use serde::{Deserialize, Serialize};

/// A compression a PMTiles header names; code 0, "unknown", names none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PmTilesCompression {
    None,
    Gzip,
    Brotli,
    Zstd,
}

impl PmTilesCompression {
    /// The compression a code names.
    pub const fn of_code(code: u8) -> Option<Self> {
        Some(match code {
            1 => Self::None,
            2 => Self::Gzip,
            3 => Self::Brotli,
            4 => Self::Zstd,
            _ => return None,
        })
    }

    /// The compression's name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Gzip => "gzip",
            Self::Brotli => "brotli",
            Self::Zstd => "zstd",
        }
    }
}
