//! A FAT directory entry's attribute byte.

use serde::{Deserialize, Serialize};

/// The attribute byte of a directory entry, as the set of facts it states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FatAttributes(pub u8);

impl FatAttributes {
    pub const READ_ONLY: u8 = 0x01;
    pub const HIDDEN: u8 = 0x02;
    pub const SYSTEM: u8 = 0x04;
    pub const VOLUME_LABEL: u8 = 0x08;
    pub const DIRECTORY: u8 = 0x10;
    pub const ARCHIVE: u8 = 0x20;
    /// The four low bits together: not a file at all, but a piece of a long name.
    pub const LONG_NAME: u8 = 0x0F;

    const NAMES: [(u8, &'static str); 6] = [
        (Self::READ_ONLY, "read_only"),
        (Self::HIDDEN, "hidden"),
        (Self::SYSTEM, "system"),
        (Self::VOLUME_LABEL, "volume_label"),
        (Self::DIRECTORY, "directory"),
        (Self::ARCHIVE, "archive"),
    ];

    /// Whether the byte sets `flag`.
    pub const fn has(self, flag: u8) -> bool {
        self.0 & flag != 0
    }

    /// Whether the entry is a piece of a long file name.
    pub const fn is_long_name(self) -> bool {
        self.0 & 0x3F == Self::LONG_NAME
    }

    /// The names of the bits that are set, in bit order; an unnamed bit is `bitN`.
    pub fn names(self) -> Vec<String> {
        (0..8)
            .map(|bit| 1u8 << bit)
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
    use super::FatAttributes;

    #[test]
    fn the_byte_is_read_as_the_facts_it_sets() {
        let directory = FatAttributes(FatAttributes::DIRECTORY | FatAttributes::HIDDEN);
        assert!(directory.has(FatAttributes::DIRECTORY));
        assert_eq!(directory.names(), vec!["hidden", "directory"]);
        assert!(FatAttributes(0x0F).is_long_name());
        assert!(!FatAttributes(0x20).is_long_name());
    }
}
