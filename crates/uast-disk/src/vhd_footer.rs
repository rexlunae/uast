//! The footer VHD states itself in: the last 512 bytes of every image.

use serde::{Deserialize, Serialize};

use crate::DiskError;
use crate::VhdKind;

/// The image's own statement about itself, in the file's last 512 bytes.
///
/// The footer is what makes a VHD a VHD: a fixed image is a plain disk followed by one,
/// a dynamic image begins with a copy and ends with one. Everything it says — the kind,
/// the size, the geometry — is also checkable, because the footer carries a checksum
/// over its own bytes, and the verdict is kept beside the claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VhdFooter {
    /// The feature bits, which say whether the image is temporary.
    pub features: u32,
    /// The footer's own version.
    pub version: u32,
    /// Where the header that follows the first copy is, or all ones for a fixed image.
    pub data_offset: u64,
    /// The program that wrote the file, as it spelled itself.
    pub creator_application: String,
    /// That program's version.
    pub creator_version: u32,
    /// The system it ran on.
    pub creator_host_os: String,
    /// The size the creator meant to make, in bytes.
    pub original_bytes: u64,
    /// The size the disk is now, in bytes.
    pub current_bytes: u64,
    /// The geometry's cylinder count.
    pub cylinders: u16,
    /// The geometry's head count.
    pub heads: u8,
    /// The geometry's sectors per track.
    pub sectors_per_track: u8,
    /// Fixed, dynamic or differencing.
    pub kind: VhdKind,
    /// The checksum the footer carries.
    pub checksum: u32,
    /// Whether that checksum is the one the footer's bytes produce.
    pub checksum_ok: bool,
    /// The image's identifier, which a differencing image's parent names.
    pub unique_id: [u8; 16],
    /// Whether a machine state was saved with the disk.
    pub saved_state: bool,
}

impl VhdFooter {
    /// How long a footer is, and how far back from the end it starts.
    pub const BYTES: u64 = 512;
    /// The eight bytes every footer begins with.
    pub const COOKIE: [u8; 8] = *b"conectix";
    /// The offset of the checksum within the footer.
    const CHECKSUM_AT: usize = 64;

    /// Reads a footer from its bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, DiskError> {
        if bytes.len() < Self::BYTES as usize {
            return Err(DiskError::Truncated);
        }
        if bytes[..8] != Self::COOKIE {
            return Err(DiskError::BadMagic {
                expected: "conectix",
                found: [bytes[0], bytes[1], bytes[2], bytes[3]],
            });
        }

        let declared = u32::from_be_bytes(field::<4>(bytes, 60));
        let kind = VhdKind::of_type(declared).ok_or(DiskError::Unknown {
            what: "disk type",
            value: u64::from(declared),
        })?;
        let checksum = u32::from_be_bytes(field::<4>(bytes, Self::CHECKSUM_AT));

        Ok(Self {
            features: u32::from_be_bytes(field::<4>(bytes, 8)),
            version: u32::from_be_bytes(field::<4>(bytes, 12)),
            data_offset: u64::from_be_bytes(field::<8>(bytes, 16)),
            creator_application: text(&bytes[28..32]),
            creator_version: u32::from_be_bytes(field::<4>(bytes, 32)),
            creator_host_os: text(&bytes[36..40]),
            original_bytes: u64::from_be_bytes(field::<8>(bytes, 40)),
            current_bytes: u64::from_be_bytes(field::<8>(bytes, 48)),
            cylinders: u16::from_be_bytes(field::<2>(bytes, 56)),
            heads: bytes[58],
            sectors_per_track: bytes[59],
            kind,
            checksum,
            checksum_ok: checksum == Self::checksum_of(bytes),
            unique_id: bytes[68..84].try_into().unwrap_or_default(),
            saved_state: bytes[84] != 0,
        })
    }

    /// The checksum a footer's bytes produce: the sum of all of them, with the checksum
    /// field itself counted as zero, complemented.
    pub fn checksum_of(bytes: &[u8]) -> u32 {
        let end = Self::CHECKSUM_AT + 4;
        let sum = bytes[..Self::BYTES as usize]
            .iter()
            .enumerate()
            .map(|(index, byte)| {
                if (Self::CHECKSUM_AT..end).contains(&index) {
                    0
                } else {
                    u32::from(*byte)
                }
            })
            .fold(0u32, u32::wrapping_add);

        !sum
    }

    /// How many bytes the geometry covers.
    ///
    /// The fields are the cylinder–head–sector geometry an old BIOS would see, and the
    /// footer's size is the geometry's size: a creator asked for a size that is not a
    /// whole number of cylinders rounds up, so this is not smaller than the size asked
    /// for and can be larger.
    pub fn geometry_bytes(&self) -> u64 {
        u64::from(self.cylinders) * u64::from(self.heads) * u64::from(self.sectors_per_track) * 512
    }

    /// The identifier as text, in the order the footer writes it.
    pub fn unique_id_text(&self) -> String {
        let id = &self.unique_id;
        let tail: String = id[10..].iter().map(|byte| format!("{byte:02x}")).collect();

        format!(
            "{:08x}-{:04x}-{:04x}-{:04x}-{tail}",
            u32::from_be_bytes(field::<4>(id, 0)),
            u16::from_be_bytes(field::<2>(id, 4)),
            u16::from_be_bytes(field::<2>(id, 6)),
            u16::from_be_bytes(field::<2>(id, 8)),
        )
    }

    /// The size of the disk the footer declares, which is what the payload holds.
    pub fn virtual_bytes(&self) -> u64 {
        self.current_bytes
    }
}

/// `N` bytes at an offset, as an array.
fn field<const N: usize>(bytes: &[u8], offset: usize) -> [u8; N] {
    bytes
        .get(offset..offset + N)
        .and_then(|slice| slice.try_into().ok())
        .unwrap_or([0u8; N])
}

/// A four-byte identifier field as text, without its trailing zeroes.
fn text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}
