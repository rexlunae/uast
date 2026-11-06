//! Which compressor a squashfs image was written with.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The compressor the superblock names, which compresses the data *and* the metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SquashfsCompression {
    /// zlib's deflate, which `mksquashfs` calls gzip.
    Gzip,
    Lzma,
    Lzo,
    Xz,
    Lz4,
    Zstd,
    /// An id this repository has no name for.
    Other(u16),
}

impl SquashfsCompression {
    /// The compressor an id names.
    pub const fn from_id(id: u16) -> Self {
        match id {
            1 => Self::Gzip,
            2 => Self::Lzma,
            3 => Self::Lzo,
            4 => Self::Xz,
            5 => Self::Lz4,
            6 => Self::Zstd,
            other => Self::Other(other),
        }
    }

    /// The id the superblock writes.
    pub const fn id(self) -> u16 {
        match self {
            Self::Gzip => 1,
            Self::Lzma => 2,
            Self::Lzo => 3,
            Self::Xz => 4,
            Self::Lz4 => 5,
            Self::Zstd => 6,
            Self::Other(id) => id,
        }
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::Gzip => "gzip",
            Self::Lzma => "lzma",
            Self::Lzo => "lzo",
            Self::Xz => "xz",
            Self::Lz4 => "lz4",
            Self::Zstd => "zstd",
            Self::Other(_) => return None,
        })
    }

    /// Whether this reader can decompress a block written with it.
    ///
    /// Only deflate: it is `mksquashfs`'s default and one small dependency decodes it. An image
    /// written with another compressor still reads to its superblock and layout, and any
    /// structure stored uncompressed (`-noI`, `-noD` and the like) still reads in full.
    pub const fn is_decodable(self) -> bool {
        matches!(self, Self::Gzip)
    }
}

impl fmt::Display for SquashfsCompression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(name) => f.write_str(name),
            None => write!(f, "compressor#{}", self.id()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SquashfsCompression;

    #[test]
    fn the_compressors_round_trip_through_their_ids() {
        for id in 1..=7u16 {
            assert_eq!(SquashfsCompression::from_id(id).id(), id);
        }
        assert_eq!(SquashfsCompression::from_id(1).to_string(), "gzip");
        assert_eq!(SquashfsCompression::from_id(9).to_string(), "compressor#9");
        assert!(SquashfsCompression::Gzip.is_decodable());
        assert!(!SquashfsCompression::Zstd.is_decodable());
    }
}
