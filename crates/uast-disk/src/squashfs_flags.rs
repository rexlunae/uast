//! The superblock's flags word, as the set of facts it states.

use serde::{Deserialize, Serialize};

/// The flags a squashfs superblock sets.
///
/// Each bit is a separate fact about how the image was written — which tables are stored
/// uncompressed, whether small files are packed into fragments, whether the image can be
/// exported over NFS — so the word is kept with a name for every bit rather than as a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SquashfsFlags(pub u16);

impl SquashfsFlags {
    pub const UNCOMPRESSED_INODES: u16 = 1 << 0;
    pub const UNCOMPRESSED_DATA: u16 = 1 << 1;
    pub const CHECK: u16 = 1 << 2;
    pub const UNCOMPRESSED_FRAGMENTS: u16 = 1 << 3;
    pub const NO_FRAGMENTS: u16 = 1 << 4;
    pub const ALWAYS_FRAGMENTS: u16 = 1 << 5;
    pub const DUPLICATES: u16 = 1 << 6;
    pub const EXPORTABLE: u16 = 1 << 7;
    pub const UNCOMPRESSED_XATTRS: u16 = 1 << 8;
    pub const NO_XATTRS: u16 = 1 << 9;
    pub const COMPRESSOR_OPTIONS: u16 = 1 << 10;
    pub const UNCOMPRESSED_IDS: u16 = 1 << 11;

    const NAMES: [(u16, &'static str); 12] = [
        (Self::UNCOMPRESSED_INODES, "uncompressed_inodes"),
        (Self::UNCOMPRESSED_DATA, "uncompressed_data"),
        (Self::CHECK, "check"),
        (Self::UNCOMPRESSED_FRAGMENTS, "uncompressed_fragments"),
        (Self::NO_FRAGMENTS, "no_fragments"),
        (Self::ALWAYS_FRAGMENTS, "always_fragments"),
        (Self::DUPLICATES, "duplicates"),
        (Self::EXPORTABLE, "exportable"),
        (Self::UNCOMPRESSED_XATTRS, "uncompressed_xattrs"),
        (Self::NO_XATTRS, "no_xattrs"),
        (Self::COMPRESSOR_OPTIONS, "compressor_options"),
        (Self::UNCOMPRESSED_IDS, "uncompressed_ids"),
    ];

    /// Whether the word sets `flag`.
    pub const fn has(self, flag: u16) -> bool {
        self.0 & flag != 0
    }

    /// The names of the flags that are set, in bit order; an unnamed bit is `bitN`.
    pub fn names(self) -> Vec<String> {
        (0..16)
            .map(|bit| 1u16 << bit)
            .filter(|flag| self.has(*flag))
            .map(|flag| {
                Self::NAMES
                    .iter()
                    .find(|(named, _)| *named == flag)
                    .map_or_else(
                        || format!("bit{}", flag.trailing_zeros()),
                        |(_, name)| (*name).to_string(),
                    )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::SquashfsFlags;

    #[test]
    fn the_word_is_read_as_the_facts_it_sets() {
        // What `mksquashfs` writes by default: duplicates removed, exportable.
        let flags = SquashfsFlags(0x00C0);
        assert!(flags.has(SquashfsFlags::EXPORTABLE));
        assert!(!flags.has(SquashfsFlags::UNCOMPRESSED_INODES));
        assert_eq!(flags.names(), vec!["duplicates", "exportable"]);

        assert_eq!(SquashfsFlags(1 << 14).names(), vec!["bit14"]);
    }
}
