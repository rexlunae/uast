//! One file in a zip archive.

/// A zip entry, from its central directory record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ZipEntry {
    pub(crate) name: String,
    /// 0 for stored, 8 for deflated.
    pub(crate) method: u16,
    /// The CRC-32 of its uncompressed bytes.
    pub(crate) crc: u32,
    pub(crate) compressed_size: u64,
    pub(crate) size: u64,
    /// Where its local file header starts.
    pub(crate) header: u64,
}
