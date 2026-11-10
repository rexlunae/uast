//! A glTF asset as a tree, its tables, and its geometry.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{GltfAccessor, GltfBuffer, GltfBufferView, GltfIssue, GltfPrimitive};

/// A glTF 2.0 asset read from a `.gltf` document or a GLB file.
///
/// The tree is the JSON tree with glTF's objects re-typed into the `mesh`
/// dialect; a GLB adds its header and chunks around it. The tables list the
/// buffers, buffer views and accessors by index with their verdicts, and the
/// primitives hold the geometry whose bytes the reader has.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GltfDocument {
    pub tree: Tree,
    /// Whether this was a GLB file.
    pub binary: bool,
    pub buffers: Vec<GltfBuffer>,
    pub buffer_views: Vec<GltfBufferView>,
    pub accessors: Vec<GltfAccessor>,
    pub primitives: Vec<GltfPrimitive>,
    pub issues: Vec<GltfIssue>,
}
