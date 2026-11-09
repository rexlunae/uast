//! A mesh as a tree and as geometry.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{GltfDocument, MeshFormat};

/// A mesh read from a file: the lossless tree, and the geometry it holds.
///
/// The geometry is a view of the tree: `vertices` are the positions in file
/// order, and each face lists indices into them from zero. An STL facet,
/// which gives its corners by value, adds its three corners as vertices of
/// their own, so shared corners are not merged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshDocument {
    pub format: MeshFormat,
    pub tree: Tree,
    pub vertices: Vec<[f64; 3]>,
    pub faces: Vec<Vec<usize>>,
}

impl From<GltfDocument> for MeshDocument {
    /// A glTF asset's primitives as one mesh: their vertices one after
    /// another, and their faces moved to index into the whole list.
    fn from(document: GltfDocument) -> Self {
        let mut vertices = Vec::new();
        let mut faces = Vec::new();
        for primitive in document.primitives {
            let base = vertices.len();
            faces.extend(
                primitive
                    .faces
                    .into_iter()
                    .map(|face| face.into_iter().map(|index| index + base).collect()),
            );
            vertices.extend(primitive.vertices);
        }
        Self {
            format: MeshFormat::Gltf,
            tree: document.tree,
            vertices,
            faces,
        }
    }
}
