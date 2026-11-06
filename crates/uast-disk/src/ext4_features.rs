//! The three feature sets an ext4 superblock declares.

use serde::{Deserialize, Serialize};

/// What an ext4 volume says it uses, as the three words the superblock writes.
///
/// The three sets differ in what a reader must do about a bit it does not know. A **compat**
/// feature can be ignored; a **ro_compat** one can be read but must not be written; an
/// **incompat** one changes the layout, so a reader that does not know it must not read the
/// volume at all. Each set is kept as its word with a name for every bit this repository knows,
/// and an unknown bit is named by its position rather than dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Ext4Features {
    pub compat: u32,
    pub incompat: u32,
    pub ro_compat: u32,
}

impl Ext4Features {
    pub const HAS_JOURNAL: u32 = 0x4;
    pub const DIR_INDEX: u32 = 0x20;

    pub const COMPRESSION: u32 = 0x1;
    pub const FILETYPE: u32 = 0x2;
    pub const RECOVER: u32 = 0x4;
    pub const JOURNAL_DEV: u32 = 0x8;
    pub const META_BG: u32 = 0x10;
    pub const EXTENT: u32 = 0x40;
    pub const BIT64: u32 = 0x80;
    pub const MMP: u32 = 0x100;
    pub const FLEX_BG: u32 = 0x200;
    pub const EA_INODE: u32 = 0x400;
    pub const DIRDATA: u32 = 0x1000;
    pub const CSUM_SEED: u32 = 0x2000;
    pub const LARGEDIR: u32 = 0x4000;
    pub const INLINE_DATA: u32 = 0x8000;
    pub const ENCRYPT: u32 = 0x10000;
    pub const CASEFOLD: u32 = 0x20000;

    pub const GDT_CSUM: u32 = 0x10;
    pub const METADATA_CSUM: u32 = 0x400;

    const COMPAT: [(u32, &'static str); 13] = [
        (0x1, "dir_prealloc"),
        (0x2, "imagic_inodes"),
        (0x4, "has_journal"),
        (0x8, "ext_attr"),
        (0x10, "resize_inode"),
        (0x20, "dir_index"),
        (0x40, "lazy_bg"),
        (0x80, "exclude_inode"),
        (0x100, "exclude_bitmap"),
        (0x200, "sparse_super2"),
        (0x400, "fast_commit"),
        (0x800, "stable_inodes"),
        (0x1000, "orphan_file"),
    ];
    const INCOMPAT: [(u32, &'static str); 16] = [
        (0x1, "compression"),
        (0x2, "filetype"),
        (0x4, "needs_recovery"),
        (0x8, "journal_dev"),
        (0x10, "meta_bg"),
        (0x40, "extent"),
        (0x80, "64bit"),
        (0x100, "mmp"),
        (0x200, "flex_bg"),
        (0x400, "ea_inode"),
        (0x1000, "dirdata"),
        (0x2000, "metadata_csum_seed"),
        (0x4000, "large_dir"),
        (0x8000, "inline_data"),
        (0x10000, "encrypt"),
        (0x20000, "casefold"),
    ];
    const RO_COMPAT: [(u32, &'static str); 17] = [
        (0x1, "sparse_super"),
        (0x2, "large_file"),
        (0x4, "btree_dir"),
        (0x8, "huge_file"),
        (0x10, "uninit_bg"),
        (0x20, "dir_nlink"),
        (0x40, "extra_isize"),
        (0x80, "has_snapshot"),
        (0x100, "quota"),
        (0x200, "bigalloc"),
        (0x400, "metadata_csum"),
        (0x800, "replica"),
        (0x1000, "read-only"),
        (0x2000, "project"),
        (0x4000, "shared_blocks"),
        (0x8000, "verity"),
        (0x10000, "orphan_present"),
    ];

    /// The incompat bits this reader interprets: every other one changes a layout it would
    /// misread, so a volume that sets one is refused.
    pub const READABLE_INCOMPAT: u32 = Self::FILETYPE
        | Self::RECOVER
        | Self::EXTENT
        | Self::BIT64
        | Self::MMP
        | Self::FLEX_BG
        | Self::EA_INODE
        | Self::CSUM_SEED
        | Self::LARGEDIR
        | Self::INLINE_DATA
        | Self::ENCRYPT
        | Self::CASEFOLD;

    /// Whether the incompat set holds `flag`.
    pub const fn incompat(self, flag: u32) -> bool {
        self.incompat & flag != 0
    }

    /// Whether the ro_compat set holds `flag`.
    pub const fn ro_compat(self, flag: u32) -> bool {
        self.ro_compat & flag != 0
    }

    /// The incompat bits set that this reader does not interpret.
    pub const fn unreadable(self) -> u32 {
        self.incompat & !Self::READABLE_INCOMPAT
    }

    /// Every feature set, by name, in the order `dumpe2fs` lists the sets.
    pub fn names(self) -> Vec<String> {
        let mut names = Vec::new();
        for (word, table, set) in [
            (self.compat, &Self::COMPAT[..], "compat"),
            (self.incompat, &Self::INCOMPAT[..], "incompat"),
            (self.ro_compat, &Self::RO_COMPAT[..], "ro_compat"),
        ] {
            for bit in 0..32 {
                let flag = 1u32 << bit;
                if word & flag == 0 {
                    continue;
                }
                names.push(
                    table
                        .iter()
                        .find(|(named, _)| *named == flag)
                        .map_or_else(|| format!("{set}_bit{bit}"), |(_, name)| name.to_string()),
                );
            }
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::Ext4Features;

    #[test]
    fn the_features_mke2fs_writes_have_names() {
        // `mke2fs -t ext4` on this machine.
        let features = Ext4Features {
            compat: 0x3C,
            incompat: 0x2C2,
            ro_compat: 0x46B,
        };
        assert_eq!(
            features.names(),
            vec![
                "has_journal",
                "ext_attr",
                "resize_inode",
                "dir_index",
                "filetype",
                "extent",
                "64bit",
                "flex_bg",
                "sparse_super",
                "large_file",
                "huge_file",
                "dir_nlink",
                "extra_isize",
                "metadata_csum",
            ]
        );
        assert_eq!(features.unreadable(), 0);
        assert!(features.ro_compat(Ext4Features::METADATA_CSUM));
    }

    #[test]
    fn a_layout_this_reader_does_not_know_is_named_and_unreadable() {
        let features = Ext4Features {
            compat: 0,
            incompat: Ext4Features::META_BG | (1 << 30),
            ro_compat: 0,
        };
        assert_eq!(features.names(), vec!["meta_bg", "incompat_bit30"]);
        assert_eq!(features.unreadable(), Ext4Features::META_BG | (1 << 30));
    }
}
