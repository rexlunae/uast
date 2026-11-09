//! A property of a glTF object whose value this reader checks.

use serde::{Deserialize, Serialize};

/// A property of a glTF object whose value this reader checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GltfProperty {
    ComponentType,
    Type,
    Count,
    ByteOffset,
    ByteLength,
    ByteStride,
    Mode,
    Uri,
    /// A reference to another object by index.
    Index,
    /// A buffer view's `buffer`.
    Buffer,
}

impl GltfProperty {
    /// The member name, `componentType`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::ComponentType => "componentType",
            Self::Type => "type",
            Self::Count => "count",
            Self::ByteOffset => "byteOffset",
            Self::ByteLength => "byteLength",
            Self::ByteStride => "byteStride",
            Self::Mode => "mode",
            Self::Uri => "uri",
            Self::Index => "index",
            Self::Buffer => "buffer",
        }
    }
}
