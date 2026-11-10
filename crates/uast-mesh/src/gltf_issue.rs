//! A rule a glTF asset breaks without being unreadable.

use serde::{Deserialize, Serialize};

use crate::{GltfCollection, GltfProperty};

/// A rule a glTF asset breaks. The asset is still read: the tree keeps every
/// byte, and the node the issue is about carries a verdict where one applies.
/// Offsets are bytes from the start of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GltfIssue {
    /// A reference at `offset` names element `index` of `collection`, which
    /// has fewer.
    DanglingReference {
        offset: u64,
        collection: GltfCollection,
        index: u64,
    },
    /// The property at `offset` holds a value glTF does not allow there.
    InvalidValue { offset: u64, property: GltfProperty },
    /// Accessor `accessor` reaches past the end of its buffer view.
    AccessorOutOfBounds { offset: u64, accessor: usize },
    /// Buffer view `buffer_view` reaches past the end of its buffer.
    BufferViewOutOfBounds { offset: u64, buffer_view: usize },
    /// Buffer `buffer` declares `declared` bytes and its data has `actual`.
    BufferLength {
        offset: u64,
        buffer: usize,
        declared: u64,
        actual: u64,
    },
    /// The primitive at `offset` names vertex `index`, past its last vertex.
    VertexIndexOutOfRange { offset: u64, index: u64 },
    /// A GLB header declares `declared` bytes and the file has `actual`.
    GlbLength { declared: u64, actual: u64 },
    /// The GLB chunk at `offset` has a length that is not a multiple of four.
    UnalignedChunk { offset: u64 },
}
