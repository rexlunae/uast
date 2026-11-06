//! The header of a VDI image: the kind, the size, and where the map and the data are.

use serde::{Deserialize, Serialize};

use crate::{DiskError, Guid, VdiKind};

/// What a VDI image says about itself, from its first 512 bytes.
///
/// The header is little-endian throughout and is not where the file begins: the first 64
/// bytes are a line of text naming the tool that wrote the image, and the signature is at
/// byte 64. Two things a VHD header carries are absent — there is no checksum, and the
/// geometry is advisory (`qemu-img` writes zeros) — and one is stated twice: the count of
/// allocated blocks, which the map also answers by being read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VdiHeader {
    /// The line of text before the header, which names the tool that wrote the image.
    pub comment: String,
    /// The format's major version; only 1 has the layout this reader interprets.
    pub version_major: u16,
    /// The format's minor version.
    pub version_minor: u16,
    /// How many bytes of header the image declares after the signature.
    pub header_bytes: u32,
    /// Dynamic, fixed, undo or differencing.
    pub kind: VdiKind,
    /// The image flags, which the format leaves to the writer.
    pub flags: u32,
    /// The free-text description, when the writer left one.
    pub description: String,
    /// Where the block map is.
    pub map_offset: u32,
    /// Where the data area, which the map's entries number blocks within, begins.
    pub data_offset: u32,
    /// The legacy geometry: cylinders, heads and sectors per track.
    pub cylinders: u32,
    pub heads: u32,
    pub sectors_per_track: u32,
    /// How many bytes a sector holds.
    pub sector_bytes: u32,
    /// How large the virtual disk is, in bytes.
    pub disk_bytes: u64,
    /// How many bytes one block covers.
    pub block_bytes: u32,
    /// How many bytes of per-block metadata precede each block's data.
    pub block_extra: u32,
    /// How many entries the map has, which is how many blocks the disk is divided into.
    pub blocks: u32,
    /// How many blocks the header says are in the file.
    pub blocks_allocated: u32,
    /// This image's identifier.
    pub image_id: Guid,
    /// The identifier of this image's current generation, which changes on every write.
    pub modification_id: Guid,
    /// The identifier of the image beneath this one (`uuidLinkage`), nil when there is none.
    pub parent_id: Guid,
    /// The parent's generation this image was made against (`uuidParentModify`), so a parent
    /// written to since can be told apart from the one this image expects.
    pub parent_modification_id: Guid,
}

impl VdiHeader {
    /// How many bytes from the start of the file this reader reads as the header.
    pub const BYTES: u64 = 512;
    /// Where the signature is: after the comment line.
    pub const SIGNATURE_AT: usize = 0x40;
    /// The signature, as the file writes it.
    pub const SIGNATURE: [u8; 4] = [0x7F, 0x10, 0xDA, 0xBE];

    /// Reads the header from the file's first 512 bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, DiskError> {
        if bytes.len() < Self::BYTES as usize {
            return Err(DiskError::Truncated);
        }
        let at = Self::SIGNATURE_AT;
        if bytes[at..at + 4] != Self::SIGNATURE {
            return Err(DiskError::BadMagic {
                expected: "7f 10 da be at byte 64",
                found: [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]],
            });
        }

        let version = u32_at(bytes, 0x44);
        let version_major = (version >> 16) as u16;
        if version_major != 1 {
            return Err(DiskError::Unsupported {
                what: "VDI version other than 1",
            });
        }
        let kind_id = u32_at(bytes, 0x4C);
        let kind = VdiKind::of_type(kind_id).ok_or(DiskError::Unknown {
            what: "image type",
            value: u64::from(kind_id),
        })?;

        Ok(Self {
            comment: text(&bytes[..0x40]),
            version_major,
            version_minor: version as u16,
            header_bytes: u32_at(bytes, 0x48),
            kind,
            flags: u32_at(bytes, 0x50),
            description: text(&bytes[0x54..0x154]),
            map_offset: u32_at(bytes, 0x154),
            data_offset: u32_at(bytes, 0x158),
            cylinders: u32_at(bytes, 0x15C),
            heads: u32_at(bytes, 0x160),
            sectors_per_track: u32_at(bytes, 0x164),
            sector_bytes: u32_at(bytes, 0x168),
            disk_bytes: u64::from_le_bytes(field(bytes, 0x170)),
            block_bytes: u32_at(bytes, 0x178),
            block_extra: u32_at(bytes, 0x17C),
            blocks: u32_at(bytes, 0x180),
            blocks_allocated: u32_at(bytes, 0x184),
            image_id: Guid::from_le_bytes(field(bytes, 0x188)),
            modification_id: Guid::from_le_bytes(field(bytes, 0x198)),
            parent_id: Guid::from_le_bytes(field(bytes, 0x1A8)),
            parent_modification_id: Guid::from_le_bytes(field(bytes, 0x1B8)),
        })
    }

    /// How many bytes the block map occupies.
    pub fn map_bytes(&self) -> u64 {
        u64::from(self.blocks) * 4
    }

    /// How many bytes of virtual disk the map can address.
    pub fn addressable_bytes(&self) -> u64 {
        u64::from(self.blocks) * u64::from(self.block_bytes)
    }

    /// Whether the header names an image beneath this one.
    pub fn has_parent(&self) -> bool {
        !self.parent_id.is_nil()
    }
}

/// `N` bytes at `at`, which the caller has already bounded.
fn field<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    bytes[at..at + N].try_into().unwrap_or([0u8; N])
}

/// A little-endian 32-bit field.
fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(field(bytes, at))
}

/// A NUL-padded text field, without its padding or a trailing newline.
fn text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end])
        .trim_end_matches('\n')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::VdiHeader;
    use crate::{DiskError, VdiKind};

    /// The first 512 bytes of `qemu-img create -f vdi probe.vdi 64M`.
    fn probe() -> Vec<u8> {
        let mut bytes = vec![0u8; 512];
        bytes[..35].copy_from_slice(b"<<< QEMU VM Virtual Disk Image >>>\n");
        bytes[0x40..0x44].copy_from_slice(&VdiHeader::SIGNATURE);
        bytes[0x44..0x48].copy_from_slice(&0x0001_0001u32.to_le_bytes());
        bytes[0x48..0x4C].copy_from_slice(&0x180u32.to_le_bytes());
        bytes[0x4C..0x50].copy_from_slice(&1u32.to_le_bytes());
        bytes[0x154..0x158].copy_from_slice(&0x200u32.to_le_bytes());
        bytes[0x158..0x15C].copy_from_slice(&0x400u32.to_le_bytes());
        bytes[0x168..0x16C].copy_from_slice(&512u32.to_le_bytes());
        bytes[0x170..0x178].copy_from_slice(&(64u64 << 20).to_le_bytes());
        bytes[0x178..0x17C].copy_from_slice(&(1u32 << 20).to_le_bytes());
        bytes[0x180..0x184].copy_from_slice(&64u32.to_le_bytes());
        bytes[0x188..0x198].copy_from_slice(&[0xAB; 16]);
        bytes
    }

    #[test]
    fn the_header_is_read_after_its_comment_line() {
        let header = VdiHeader::parse(&probe()).expect("a header");

        assert_eq!(header.comment, "<<< QEMU VM Virtual Disk Image >>>");
        assert_eq!((header.version_major, header.version_minor), (1, 1));
        assert_eq!(header.kind, VdiKind::Dynamic);
        assert_eq!(header.map_offset, 0x200);
        assert_eq!(header.data_offset, 0x400);
        assert_eq!(header.disk_bytes, 64 << 20);
        assert_eq!(header.block_bytes, 1 << 20);
        assert_eq!(header.blocks, 64);
        assert_eq!(header.blocks_allocated, 0);
        assert_eq!(header.map_bytes(), 256);
        assert_eq!(header.addressable_bytes(), 64 << 20);
        assert!(!header.image_id.is_nil());
        assert!(!header.has_parent());
    }

    #[test]
    fn a_signature_anywhere_but_byte_sixty_four_is_not_one() {
        let mut bytes = probe();
        bytes.copy_within(0x40..0x44, 0);
        bytes[0x40..0x44].fill(0);

        assert!(matches!(
            VdiHeader::parse(&bytes),
            Err(DiskError::BadMagic { .. })
        ));
        assert_eq!(VdiHeader::parse(&bytes[..511]), Err(DiskError::Truncated));
    }

    #[test]
    fn a_version_or_kind_outside_the_format_is_refused() {
        let mut bytes = probe();
        bytes[0x44..0x48].copy_from_slice(&0x0000_0001u32.to_le_bytes());
        assert!(matches!(
            VdiHeader::parse(&bytes),
            Err(DiskError::Unsupported { .. })
        ));

        let mut bytes = probe();
        bytes[0x4C..0x50].copy_from_slice(&9u32.to_le_bytes());
        assert_eq!(
            VdiHeader::parse(&bytes),
            Err(DiskError::Unknown {
                what: "image type",
                value: 9
            })
        );
    }
}
