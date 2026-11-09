//! A PMTiles archive's header.

use crate::{PmTilesCompression, PmTilesTileType};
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
    /// The compressions, or `None` when the header says "unknown".
    pub internal_compression: Option<PmTilesCompression>,
    pub tile_compression: Option<PmTilesCompression>,
    /// The tile type, or `None` when the header says "unknown".
    pub tile_type: Option<PmTilesTileType>,
    pub min_zoom: u8,
    pub max_zoom: u8,
    /// The longitude-latitude bounds, stored as degrees times 10⁷.
    pub bounds: Envelope,
    pub center: Position,
    pub center_zoom: u8,
}
