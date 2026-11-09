//! One buffer of a glTF asset, as read.

use serde::{Deserialize, Serialize};

/// One buffer of a glTF asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GltfBuffer {
    /// Byte offset of the buffer's object in the file.
    pub offset: u64,
    pub byte_length: u64,
    /// The URI as written, decoded from its JSON string; `None` for a GLB's
    /// binary chunk.
    pub uri: Option<String>,
    /// Whether the reader has the bytes: a GLB's binary chunk or a `data:`
    /// URI. An external file is not followed.
    pub loaded: bool,
}
