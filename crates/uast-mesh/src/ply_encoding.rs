//! How a PLY file writes its data.

use uast_core::ByteOrder;

/// The encoding a PLY header's `format` line names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlyEncoding {
    /// `ascii`: numbers as text, separated by spaces.
    Ascii,
    /// `binary_little_endian` or `binary_big_endian`.
    Binary(ByteOrder),
}

impl PlyEncoding {
    pub(crate) fn from_name(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"ascii" => Self::Ascii,
            b"binary_little_endian" => Self::Binary(ByteOrder::Little),
            b"binary_big_endian" => Self::Binary(ByteOrder::Big),
            _ => return None,
        })
    }
}
