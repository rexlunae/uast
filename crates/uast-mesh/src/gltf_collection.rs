//! The top-level arrays of a glTF asset that others refer into.

use serde::{Deserialize, Serialize};

/// A top-level array of a glTF asset that other objects refer into by index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GltfCollection {
    Scenes,
    Nodes,
    Meshes,
    Accessors,
    BufferViews,
    Buffers,
}

impl GltfCollection {
    /// Every collection this reader interprets.
    pub const ALL: [Self; 6] = [
        Self::Scenes,
        Self::Nodes,
        Self::Meshes,
        Self::Accessors,
        Self::BufferViews,
        Self::Buffers,
    ];

    /// The member name the array has, `bufferViews`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Scenes => "scenes",
            Self::Nodes => "nodes",
            Self::Meshes => "meshes",
            Self::Accessors => "accessors",
            Self::BufferViews => "bufferViews",
            Self::Buffers => "buffers",
        }
    }
}
