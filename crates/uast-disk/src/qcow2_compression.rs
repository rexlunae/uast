//! How the compressed clusters of a qcow2 image are compressed.

use serde::{Deserialize, Serialize};

/// How the compressed clusters of an image are compressed.
///
/// The format started with one algorithm and added a second, so the set is closed
/// and versioned rather than an open name: a bit in `incompatible_features` says
/// which, and an image that sets neither uses the original. A reader that guessed
/// would hand back a stream it cannot decode as if it had decoded it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Qcow2Compression {
    /// The original: a zlib stream per cluster.
    Zlib,
    /// A zstd stream per cluster.
    Zstd,
}

impl Qcow2Compression {
    /// The bit of `incompatible_features` that names the algorithm.
    pub const TYPE_BIT: u64 = 1 << 3;

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Zlib => "zlib",
            Self::Zstd => "zstd",
        }
    }

    /// The algorithm the header's feature bits name.
    pub const fn of_features(incompatible: u64) -> Self {
        if incompatible & Self::TYPE_BIT == 0 {
            Self::Zlib
        } else {
            Self::Zstd
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Qcow2Compression;

    #[test]
    fn the_feature_bit_names_the_algorithm() {
        assert_eq!(Qcow2Compression::of_features(0), Qcow2Compression::Zlib);
        assert_eq!(
            Qcow2Compression::of_features(Qcow2Compression::TYPE_BIT),
            Qcow2Compression::Zstd
        );
        // Other bits do not change the algorithm.
        assert_eq!(Qcow2Compression::of_features(0b11), Qcow2Compression::Zlib);
        assert_eq!(Qcow2Compression::Zlib.name(), "zlib");
        assert_eq!(Qcow2Compression::Zstd.name(), "zstd");
    }
}
