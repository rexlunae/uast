//! How much a mesh reader will take.

use serde::{Deserialize, Serialize};

/// The bounds a reader holds a file to before it builds a node for it.
///
/// A mesh with millions of facets is still one node per facet, so the bound
/// is on items: vertices, faces and other element instances, counted across
/// the file. A count a header declares is checked before anything is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshLimits {
    /// The most vertices, faces, normals and records one file may hold.
    pub max_items: u64,
}

impl MeshLimits {
    /// Ten million items: a detailed scan, well inside memory.
    pub const DEFAULT: Self = Self {
        max_items: 10_000_000,
    };
}

impl Default for MeshLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}
