//! One data block of a squashfs file.

use serde::{Deserialize, Serialize};

/// One block of a file's data: where it is in the image and how it is stored.
///
/// The inode lists one size word per block. Bit 24 of the word says the block is stored
/// uncompressed, the low 24 bits are how many bytes it takes in the image, and a word of zero is
/// a **sparse** block — a block of zeros that takes no bytes at all. The blocks are stored back
/// to back, so a block's address is the file's start plus the sizes of the blocks before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SquashfsBlock {
    /// Where the block's stored bytes begin in the image.
    pub begin: u64,
    /// How many bytes it takes in the image; zero for a sparse block.
    pub stored_bytes: u32,
    /// Whether those bytes are compressed.
    pub compressed: bool,
}

impl SquashfsBlock {
    /// The bit of a size word that says the block is stored as it is.
    pub const UNCOMPRESSED: u32 = 1 << 24;

    /// A block from its size word, at `begin`.
    pub const fn from_word(begin: u64, word: u32) -> Self {
        Self {
            begin,
            stored_bytes: word & (Self::UNCOMPRESSED - 1),
            compressed: word & Self::UNCOMPRESSED == 0 && word != 0,
        }
    }

    /// Whether the block is sparse: zeros that take no bytes.
    pub const fn is_sparse(&self) -> bool {
        self.stored_bytes == 0
    }

    /// Where the block's stored bytes end. An address the image could not hold saturates rather
    /// than wrapping, so a check against the image's length refuses it.
    pub const fn end(&self) -> u64 {
        self.begin.saturating_add(self.stored_bytes as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::SquashfsBlock;

    #[test]
    fn a_size_word_says_how_a_block_is_stored() {
        let compressed = SquashfsBlock::from_word(96, 4000);
        assert!(compressed.compressed);
        assert_eq!(compressed.end(), 4096);

        let stored = SquashfsBlock::from_word(96, SquashfsBlock::UNCOMPRESSED | 131_072);
        assert!(!stored.compressed);
        assert_eq!(stored.stored_bytes, 131_072);

        // A start an image could not hold does not wrap round to a small end.
        assert_eq!(SquashfsBlock::from_word(u64::MAX - 1, 5).end(), u64::MAX);

        let sparse = SquashfsBlock::from_word(96, 0);
        assert!(sparse.is_sparse());
        assert!(!sparse.compressed);
        assert_eq!(sparse.end(), 96);
    }
}
