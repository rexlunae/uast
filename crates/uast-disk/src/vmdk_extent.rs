//! One extent a VMDK descriptor names.

use serde::{Deserialize, Serialize};

use crate::{VmdkAccess, VmdkExtentKind};

/// One line of the descriptor's extent description.
///
/// The extents are the disk in order: the first covers sectors `0..sectors`, the next starts
/// where it ends. The line is `ACCESS SECTORS KIND "FILE" OFFSET`, and the file and the offset
/// are there only for the kinds that have them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmdkExtent {
    pub access: VmdkAccess,
    /// How many 512-byte sectors of the disk the extent holds.
    pub sectors: u64,
    pub kind: VmdkExtentKind,
    /// The file the extent is in, relative to the descriptor, when the kind has one.
    pub file: Option<String>,
    /// Where in that file the extent's first sector is, in sectors, when the kind states it.
    pub offset: Option<u64>,
}

impl VmdkExtent {
    /// Reads one extent line, when the line is one.
    pub fn parse(line: &str) -> Option<Self> {
        // Fields are separated by any run of whitespace, so an aligned line reads the same.
        let (access, rest) = word(line)?;
        let access = VmdkAccess::of_name(access)?;
        let (sectors, rest) = word(rest)?;
        let sectors = sectors.parse().ok()?;
        let (kind, rest) = word(rest)?;
        let kind = VmdkExtentKind::of_name(kind);

        // The file name is quoted, and may hold spaces.
        let rest = rest.trim();
        let (file, rest) = match rest.strip_prefix('"') {
            Some(quoted) => {
                let (name, rest) = quoted.split_once('"')?;
                (Some(name.to_string()), rest.trim())
            }
            None => (None, rest),
        };
        let offset = if rest.is_empty() {
            None
        } else {
            Some(rest.split_whitespace().next()?.parse().ok()?)
        };

        Some(Self {
            access,
            sectors,
            kind,
            file,
            offset,
        })
    }

    /// How many bytes of the disk the extent holds.
    pub fn bytes(&self) -> u64 {
        self.sectors.saturating_mul(512)
    }
}

/// The first whitespace-separated word of `text`, and what follows it.
fn word(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    if text.is_empty() {
        return None;
    }
    Some(text.split_once(char::is_whitespace).unwrap_or((text, "")))
}

#[cfg(test)]
mod tests {
    use super::VmdkExtent;
    use crate::{VmdkAccess, VmdkExtentKind};

    #[test]
    fn the_extent_lines_qemu_writes_are_read() {
        let flat = VmdkExtent::parse("RW 16384 FLAT \"f-flat.vmdk\" 0").expect("an extent");
        assert_eq!(flat.access, VmdkAccess::ReadWrite);
        assert_eq!(flat.sectors, 16384);
        assert_eq!(flat.kind, VmdkExtentKind::Flat);
        assert_eq!(flat.file.as_deref(), Some("f-flat.vmdk"));
        assert_eq!(flat.offset, Some(0));
        assert_eq!(flat.bytes(), 8 << 20);

        // Aligned with runs of spaces and tabs, the line is the same extent.
        let aligned = VmdkExtent::parse("RW  16384\tFLAT   \"f-flat.vmdk\"  0").expect("an extent");
        assert_eq!(aligned, flat);

        let sparse = VmdkExtent::parse("RW 131072 SPARSE \"my disk.vmdk\"").expect("an extent");
        assert_eq!(sparse.kind, VmdkExtentKind::Sparse);
        assert_eq!(sparse.file.as_deref(), Some("my disk.vmdk"));
        assert_eq!(sparse.offset, None);

        let zero = VmdkExtent::parse("RDONLY 2048 ZERO").expect("an extent");
        assert_eq!(zero.access, VmdkAccess::ReadOnly);
        assert_eq!(zero.file, None);
    }

    #[test]
    fn a_line_that_is_not_an_extent_is_not_one() {
        assert_eq!(VmdkExtent::parse("version=1"), None);
        assert_eq!(VmdkExtent::parse("RW many SPARSE \"x\""), None);
        assert_eq!(VmdkExtent::parse("RW 10 SPARSE \"unterminated"), None);
    }
}
