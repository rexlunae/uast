//! One buffer view of a glTF asset, as read.

use serde::{Deserialize, Serialize};

/// One buffer view of a glTF asset: a byte range of a buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GltfBufferView {
    /// Byte offset of the buffer view's object in the file.
    pub offset: u64,
    /// The buffer it slices, or `None` when the reference is missing.
    pub buffer: Option<usize>,
    pub byte_offset: u64,
    pub byte_length: u64,
    pub byte_stride: Option<u64>,
    /// Whether the range ends inside its buffer's declared length, or `None`
    /// when the buffer it names does not exist.
    pub bounds_ok: Option<bool>,
}
