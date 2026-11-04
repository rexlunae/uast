//! The partition types the GUID table defines.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A 128-bit identifier as the format stores it.
///
/// The first three fields of a GUID are written little-endian and the rest are
/// written in order, so the bytes in a file are not the bytes of the string a
/// person reads. The type keeps the stored bytes and converts once, at the
/// boundary, rather than leaving every caller to get the order right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Guid([u8; 16]);

impl Guid {
    /// The all-zero identifier, which names no type.
    pub const NIL: Guid = Guid([0u8; 16]);

    /// The GUID these sixteen bytes name, in the order the file stores them.
    pub const fn from_le_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// The bytes, in the order the file stores them.
    pub const fn to_le_bytes(self) -> [u8; 16] {
        self.0
    }

    /// Whether this is the identifier that names nothing.
    pub fn is_nil(&self) -> bool {
        self.0 == Self::NIL.0
    }

    /// The identifier as it is written: `0FC63DAF-8483-4772-8E79-3D69D8477DE4`.
    ///
    /// The first three groups are read little-endian and the last two in order,
    /// which is what turns stored bytes back into the string a person reads.
    pub fn to_string_canonical(self) -> String {
        let b = self.0;
        format!(
            "{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
            u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            u16::from_le_bytes([b[4], b[5]]),
            u16::from_le_bytes([b[6], b[7]]),
            b[8],
            b[9],
            b[10],
            b[11],
            b[12],
            b[13],
            b[14],
            b[15],
        )
    }

    /// The bytes a written identifier names, which is how the table states the
    /// types it knows.
    pub fn from_canonical(text: &str) -> Option<Self> {
        let groups: Vec<&str> = text.split('-').collect();
        if groups.len() != 5 || groups.iter().map(|g| g.len()).ne([8, 4, 4, 4, 12]) {
            return None;
        }

        let hex = |group: &str| -> Option<Vec<u8>> {
            (0..group.len())
                .step_by(2)
                .map(|index| u8::from_str_radix(&group[index..index + 2], 16).ok())
                .collect()
        };

        let first = hex(groups[0])?;
        let second = hex(groups[1])?;
        let third = hex(groups[2])?;
        let fourth = hex(groups[3])?;
        let fifth = hex(groups[4])?;

        let mut bytes = [0u8; 16];
        // The first three fields are little-endian on disk, the rest are in order.
        bytes[0..4].copy_from_slice(&[first[3], first[2], first[1], first[0]]);
        bytes[4..6].copy_from_slice(&[second[1], second[0]]);
        bytes[6..8].copy_from_slice(&[third[1], third[0]]);
        bytes[8..10].copy_from_slice(&fourth);
        bytes[10..16].copy_from_slice(&fifth);

        Some(Self(bytes))
    }
}

impl fmt::Display for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_canonical())
    }
}

/// The type of a partition, as the table the format's owner keeps defines it.
///
/// The identifier is a closed set with meaning — an EFI system partition, a Linux
/// filesystem, an APFS container — and a reader holding sixteen bytes has to ship
/// someone else's table to say what a partition is. The set is a type here, with
/// the tail carried exactly as it was written.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GptPartitionType {
    /// No type: the entry is unused.
    Unused,
    /// EFI system partition, where a machine looks for its bootloader.
    EfiSystem,
    /// BIOS boot partition, for a bootloader an EFI cannot hold.
    BiosBoot,
    /// Microsoft reserved partition, which has no filesystem of its own.
    MicrosoftReserved,
    /// Microsoft basic data, a filesystem NTFS usually claims.
    MicrosoftBasicData,
    /// A Linux filesystem, whatever filesystem that turns out to be.
    LinuxFilesystem,
    /// A Linux swap area.
    LinuxSwap,
    /// A Linux LVM physical volume.
    LinuxLvm,
    /// A Linux software RAID member.
    LinuxRaid,
    /// A Linux dm-crypt (LUKS) container.
    LinuxLuks,
    /// An Apple APFS container.
    AppleApfs,
    /// An Apple HFS+ volume.
    AppleHfsPlus,
    /// A FreeBSD slice.
    FreeBsd,
    /// A ZFS member.
    Zfs,
    /// A type this repository has no name for, carried as its identifier.
    Other(Guid),
}

impl GptPartitionType {
    /// The types this repository names, and the identifier each is written as.
    const NAMED: [(GptPartitionType, &'static str); 13] = [
        (
            GptPartitionType::EfiSystem,
            "C12A7328-F81F-11D2-BA4B-00A0C93EC93B",
        ),
        (
            GptPartitionType::BiosBoot,
            "21686148-6449-6E6F-744E-656564454649",
        ),
        (
            GptPartitionType::MicrosoftReserved,
            "E3C9E316-0B5C-4DB8-817D-F92DF00215AE",
        ),
        (
            GptPartitionType::MicrosoftBasicData,
            "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7",
        ),
        (
            GptPartitionType::LinuxFilesystem,
            "0FC63DAF-8483-4772-8E79-3D69D8477DE4",
        ),
        (
            GptPartitionType::LinuxSwap,
            "0657FD6D-A4AB-43C4-84E5-0933C84B4F4F",
        ),
        (
            GptPartitionType::LinuxLvm,
            "E6D6D379-F507-44C2-A23C-238F2A3DF928",
        ),
        (
            GptPartitionType::LinuxRaid,
            "A19D880F-05FC-4D3B-A006-743F0F84911E",
        ),
        (
            GptPartitionType::LinuxLuks,
            "CA7D7CCB-63ED-4C53-861C-1742536059CC",
        ),
        (
            GptPartitionType::AppleApfs,
            "7C3457EF-0000-11AA-AA11-00306543ECAC",
        ),
        (
            GptPartitionType::AppleHfsPlus,
            "48465300-0000-11AA-AA11-00306543ECAC",
        ),
        (
            GptPartitionType::FreeBsd,
            "516E7CB4-6ECF-11D6-8FF8-00022D09712B",
        ),
        (
            GptPartitionType::Zfs,
            "6A898CC3-1DD2-11B2-99A6-080020736631",
        ),
    ];

    /// The type an identifier names.
    pub fn from_guid(guid: Guid) -> Self {
        if guid.is_nil() {
            return Self::Unused;
        }

        for (named, text) in Self::NAMED {
            if Guid::from_canonical(text) == Some(guid) {
                return named;
            }
        }

        Self::Other(guid)
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Unused => "unused",
            Self::EfiSystem => "efi-system",
            Self::BiosBoot => "bios-boot",
            Self::MicrosoftReserved => "microsoft-reserved",
            Self::MicrosoftBasicData => "microsoft-basic-data",
            Self::LinuxFilesystem => "linux-filesystem",
            Self::LinuxSwap => "linux-swap",
            Self::LinuxLvm => "linux-lvm",
            Self::LinuxRaid => "linux-raid",
            Self::LinuxLuks => "linux-luks",
            Self::AppleApfs => "apple-apfs",
            Self::AppleHfsPlus => "apple-hfs-plus",
            Self::FreeBsd => "freebsd",
            Self::Zfs => "zfs",
            // An unknown type is named by its identifier, which is the only name
            // it has.
            Self::Other(_) => "other",
        }
    }

    /// The identifier this type is written as, when it has one.
    pub fn guid(&self) -> Option<Guid> {
        match self {
            Self::Unused => None,
            Self::Other(guid) => Some(*guid),
            named => Self::NAMED
                .iter()
                .find(|(candidate, _)| candidate == named)
                .and_then(|(_, text)| Guid::from_canonical(text)),
        }
    }
}

impl fmt::Display for GptPartitionType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::{GptPartitionType, Guid};

    const LINUX_FILESYSTEM: &str = "0FC63DAF-8483-4772-8E79-3D69D8477DE4";

    #[test]
    fn an_identifier_is_read_in_the_order_the_file_stores_it() {
        let guid = Guid::from_canonical(LINUX_FILESYSTEM).expect("a GUID");

        // The first three groups are little-endian on disk, so `0FC63DAF` is
        // stored `AF 3D C6 0F`.
        assert_eq!(
            &guid.to_le_bytes()[..4],
            &[0xAF, 0x3D, 0xC6, 0x0F],
            "the first group is reversed"
        );
        assert_eq!(&guid.to_le_bytes()[4..8], &[0x83, 0x84, 0x72, 0x47]);
        assert_eq!(
            &guid.to_le_bytes()[8..],
            &[0x8E, 0x79, 0x3D, 0x69, 0xD8, 0x47, 0x7D, 0xE4]
        );

        // And back again, read in the order the file stores it.
        assert_eq!(guid.to_string_canonical(), LINUX_FILESYSTEM);
        assert_eq!(
            Guid::from_le_bytes([
                0xAF, 0x3D, 0xC6, 0x0F, 0x83, 0x84, 0x72, 0x47, 0x8E, 0x79, 0x3D, 0x69, 0xD8, 0x47,
                0x7D, 0xE4
            ])
            .to_string_canonical(),
            LINUX_FILESYSTEM
        );
    }

    #[test]
    fn a_malformed_identifier_is_refused() {
        assert_eq!(Guid::from_canonical("0FC63DAF-8483-4772-8E79"), None);
        assert_eq!(
            Guid::from_canonical("0FC63DAF-8483-4772-8E79-3D69D8477DE"),
            None
        );
        assert_eq!(
            Guid::from_canonical("0FC63DAF-8483-4772-8E79-3D69D8477DEZ"),
            None
        );
    }

    #[test]
    fn the_named_types_round_trip_through_their_identifiers() {
        for (named, text) in GptPartitionType::NAMED {
            let guid = Guid::from_canonical(text).expect("a GUID");
            assert_eq!(GptPartitionType::from_guid(guid), named, "{named}");
            assert_eq!(named.guid(), Some(guid));
            assert_eq!(named.to_string(), named.name());
        }
    }

    #[test]
    fn an_unused_entry_is_the_zero_identifier() {
        let unused = GptPartitionType::from_guid(Guid::NIL);

        assert_eq!(unused, GptPartitionType::Unused);
        assert_eq!(unused.guid(), None);
        assert_eq!(unused.to_string(), "unused");
    }

    #[test]
    fn a_type_the_table_does_not_name_is_carried_as_its_identifier() {
        let guid = Guid::from_le_bytes([0x11; 16]);
        let other = GptPartitionType::from_guid(guid);

        assert_eq!(other, GptPartitionType::Other(guid));
        assert_eq!(other.name(), "other");
        assert_eq!(other.guid(), Some(guid));
        // Its identifier is printed with it, since the name is not enough.
        assert_eq!(other.guid().expect("a GUID").to_string(), guid.to_string());
    }
}
