//! The type of a GLB chunk.

use serde::{Deserialize, Serialize};

/// The type of a GLB chunk, its four-byte tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GlbChunkType {
    /// `JSON`, the asset's structure; always the first chunk.
    Json,
    /// `BIN\0`, the bytes of buffer 0.
    Bin,
    /// A tag glTF 2.0 does not define, which a reader skips.
    Other(u32),
}

impl GlbChunkType {
    /// The type a little-endian tag names.
    pub const fn from_tag(tag: u32) -> Self {
        match tag {
            0x4E4F_534A => Self::Json,
            0x004E_4942 => Self::Bin,
            other => Self::Other(other),
        }
    }

    /// The name the tree gives it: `JSON`, `BIN`, or the tag in hex.
    pub fn name(self) -> String {
        match self {
            Self::Json => "JSON".to_string(),
            Self::Bin => "BIN".to_string(),
            Self::Other(tag) => format!("0x{tag:08X}"),
        }
    }
}
