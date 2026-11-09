//! The glTF entry point.

use serde::{Deserialize, Serialize};

use crate::{GltfDocument, GltfError, MeshLimits};

/// A reader for glTF 2.0, as a `.gltf` JSON document or a GLB file.
///
/// The JSON is read by `uast-json` first, so every byte stays where that
/// reader puts it, and then glTF's objects are re-typed into the `mesh`
/// dialect: each element of `scenes`, `nodes`, `meshes` (and a mesh's
/// `primitives`), `accessors`, `bufferViews` and `buffers` becomes a
/// `Scene`, `SceneNode`, `Mesh`, `Primitive`, `Accessor`, `BufferView` or
/// `Buffer` carrying its `index`. Only those positions are interpreted, so an
/// `extras` object that happens to hold a `primitives` array is still data.
///
/// A GLB file is lossless by byte span: its header, each chunk's length and
/// type, and the binary chunk's data are tokens, and the JSON chunk is the
/// JSON tree at its place in the file.
///
/// glTF states each fact twice in places, and each pair is a verdict on the
/// node: an `Accessor`'s `bounds_ok` (its last element ends inside its buffer
/// view), a `BufferView`'s `bounds_ok` (it ends inside its buffer), a
/// `Buffer`'s `length_ok` (its `byteLength` against the bytes a GLB's binary
/// chunk or a `data:` URI holds), and the GLB `Asset`'s `length_ok` (its
/// header's length against the file's). A broken rule is listed in
/// [`GltfDocument::issues`] and the asset is still read.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GltfParser {
    pub limits: MeshLimits,
}

impl GltfParser {
    /// A reader with `limits` in place of the defaults; `max_items` bounds
    /// the accessor elements decoded for geometry.
    pub fn with_limits(limits: MeshLimits) -> Self {
        Self { limits }
    }

    /// Reads a GLB file when `bytes` open with its magic, and a `.gltf`
    /// document otherwise.
    pub fn read(&self, bytes: &[u8]) -> Result<GltfDocument, GltfError> {
        if bytes.starts_with(crate::gltf::MAGIC) {
            crate::gltf::read_binary(bytes, self.limits)
        } else {
            crate::gltf::read_text(bytes, self.limits)
        }
    }

    /// Reads `bytes` with the default limits.
    pub fn parse(bytes: &[u8]) -> Result<GltfDocument, GltfError> {
        Self::default().read(bytes)
    }
}
