//! A PMTiles archive's header.

use serde::{Deserialize, Serialize};
use uast_core::{Envelope, Position, Tree};

/// The fixed 127-byte header of a PMTiles version 3 archive: where its
/// directories, metadata and tiles are, how they are compressed, what the tiles
/// are, and the area and zooms they cover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmTilesHeader {
    pub tree: Tree,
    pub version: u8,
    /// Offset and length of each section.
    pub root_directory: (u64, u64),
    pub metadata: (u64, u64),
    pub leaf_directories: (u64, u64),
    pub tile_data: (u64, u64),
    pub addressed_tiles: u64,
    pub tile_entries: u64,
    pub tile_contents: u64,
    pub clustered: bool,
    /// Compression codes: 0 unknown, 1 none, 2 gzip, 3 brotli, 4 zstd.
    pub internal_compression: u8,
    pub tile_compression: u8,
    /// Tile type codes: 0 unknown, 1 MVT, 2 PNG, 3 JPEG, 4 WebP, 5 AVIF.
    pub tile_type: u8,
    pub min_zoom: u8,
    pub max_zoom: u8,
    /// The longitude-latitude bounds, stored as degrees times 10⁷.
    pub bounds: Envelope,
    pub center: Position,
    pub center_zoom: u8,
}

impl PmTilesHeader {
    /// The name of a compression code.
    pub const fn compression_name(code: u8) -> &'static str {
        match code {
            1 => "none",
            2 => "gzip",
            3 => "brotli",
            4 => "zstd",
            _ => "unknown",
        }
    }

    /// The name of a tile type code.
    pub const fn tile_type_name(code: u8) -> &'static str {
        match code {
            1 => "mvt",
            2 => "png",
            3 => "jpeg",
            4 => "webp",
            5 => "avif",
            _ => "unknown",
        }
    }
}
