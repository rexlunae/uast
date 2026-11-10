//! The bytes of a glTF buffer the reader has.

/// The bytes of a buffer the reader has: a GLB's binary chunk, borrowed, or
/// a `data:` URI's, decoded.
pub(crate) enum BufferData<'a> {
    Borrowed(&'a [u8]),
    Owned(Vec<u8>),
}

impl BufferData<'_> {
    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Self::Borrowed(bytes) => bytes,
            Self::Owned(bytes) => bytes,
        }
    }
}
