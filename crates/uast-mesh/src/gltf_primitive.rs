//! The geometry of one glTF mesh primitive.

use serde::{Deserialize, Serialize};

use crate::PrimitiveMode;

/// The geometry one mesh primitive holds, when its bytes are at hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GltfPrimitive {
    /// The mesh it belongs to, by index.
    pub mesh: usize,
    /// Its index within the mesh's `primitives`.
    pub index: usize,
    pub mode: PrimitiveMode,
    /// The `POSITION` accessor's elements, in order.
    pub vertices: Vec<[f64; 3]>,
    /// Triangles by index into `vertices`, from the `indices` accessor or,
    /// without one, from the vertices in order. Empty for points and lines.
    pub faces: Vec<Vec<usize>>,
}
