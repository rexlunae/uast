//! The partition types a master boot record names.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The type byte of one record in a master boot record.
///
/// The type is a single byte from a table the format's owner keeps, and the table
/// is older than the GUID one and still in use: `0x83` is a Linux filesystem,
/// `0x0C` a FAT32 partition addressed by LBA, `0xEE` the placeholder that says a
/// GUID table follows. A reader holding a `0x83` has to ship someone else's table
/// to say what a partition holds, so the set is a type here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MbrPartitionType {
    /// No type: the record is unused.
    Empty,
    /// A FAT12 filesystem.
    Fat12,
    /// A FAT16 filesystem.
    Fat16,
    /// A FAT32 filesystem, addressed by CHS only.
    Fat32,
    /// A FAT32 filesystem addressed by LBA, which is what modern tools write.
    Fat32Lba,
    /// An NTFS or exFAT filesystem.
    NtfsOrExfat,
    /// A Windows recovery partition.
    WindowsRecovery,
    /// An EFI system partition.
    EfiSystem,
    /// A GPT protective entry: the rest of the disk is a GUID table.
    Protective,
    /// An extended partition, whose records hold logical partitions.
    Extended,
    /// An extended partition whose records are addressed by LBA.
    ExtendedLba,
    /// A Linux filesystem.
    LinuxFilesystem,
    /// A Linux swap area.
    LinuxSwap,
    /// A Linux extended partition.
    LinuxExtended,
    /// A Linux software RAID member.
    LinuxRaid,
    /// A Linux LVM physical volume.
    LinuxLvm,
    /// A FreeBSD slice.
    FreeBsd,
    /// A NetBSD slice.
    NetBsd,
    /// An HFS or HFS+ volume.
    Hfs,
    /// A type this repository has no name for, carried as its byte.
    Other(u8),
}

impl MbrPartitionType {
    /// The types this repository names, as the format writes them.
    const NAMED: [(MbrPartitionType, u8); 19] = [
        (MbrPartitionType::Empty, 0x00),
        (MbrPartitionType::Fat12, 0x01),
        (MbrPartitionType::Fat16, 0x06),
        (MbrPartitionType::Fat32, 0x0B),
        (MbrPartitionType::Fat32Lba, 0x0C),
        (MbrPartitionType::NtfsOrExfat, 0x07),
        (MbrPartitionType::WindowsRecovery, 0x27),
        (MbrPartitionType::EfiSystem, 0xEF),
        (MbrPartitionType::Protective, 0xEE),
        (MbrPartitionType::Extended, 0x05),
        (MbrPartitionType::ExtendedLba, 0x0F),
        (MbrPartitionType::LinuxFilesystem, 0x83),
        (MbrPartitionType::LinuxSwap, 0x82),
        (MbrPartitionType::LinuxExtended, 0x85),
        (MbrPartitionType::LinuxRaid, 0xFD),
        (MbrPartitionType::LinuxLvm, 0x8E),
        (MbrPartitionType::FreeBsd, 0xA5),
        (MbrPartitionType::NetBsd, 0xA9),
        (MbrPartitionType::Hfs, 0xAF),
    ];

    /// The type a byte names.
    pub fn from_code(code: u8) -> Self {
        Self::NAMED
            .iter()
            .find(|(_, named)| *named == code)
            .map(|(partition_type, _)| *partition_type)
            .unwrap_or(Self::Other(code))
    }

    /// The byte this type is written as.
    pub fn code(self) -> u8 {
        Self::NAMED
            .iter()
            .find(|(named, _)| *named == self)
            .map(|(_, code)| *code)
            .unwrap_or(match self {
                Self::Other(code) => code,
                _ => 0,
            })
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Fat12 => "fat12",
            Self::Fat16 => "fat16",
            Self::Fat32 => "fat32",
            Self::Fat32Lba => "fat32-lba",
            Self::NtfsOrExfat => "ntfs-or-exfat",
            Self::WindowsRecovery => "windows-recovery",
            Self::EfiSystem => "efi-system",
            Self::Protective => "gpt-protective",
            Self::Extended => "extended",
            Self::ExtendedLba => "extended-lba",
            Self::LinuxFilesystem => "linux-filesystem",
            Self::LinuxSwap => "linux-swap",
            Self::LinuxExtended => "linux-extended",
            Self::LinuxRaid => "linux-raid",
            Self::LinuxLvm => "linux-lvm",
            Self::FreeBsd => "freebsd",
            Self::NetBsd => "netbsd",
            Self::Hfs => "hfs",
            Self::Other(_) => "other",
        }
    }

    /// Whether the record says the rest of the disk is a GUID table.
    pub const fn is_protective(self) -> bool {
        matches!(self, Self::Protective)
    }
}

impl fmt::Display for MbrPartitionType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::MbrPartitionType;

    #[test]
    fn types_round_trip_through_their_bytes() {
        for (partition_type, code) in MbrPartitionType::NAMED {
            assert_eq!(
                MbrPartitionType::from_code(code),
                partition_type,
                "{partition_type}"
            );
            assert_eq!(partition_type.code(), code, "{partition_type}");
            assert_eq!(partition_type.to_string(), partition_type.name());
        }
    }

    #[test]
    fn the_codes_the_disks_here_carry_are_named() {
        // The protective entry a GUID disk writes, and the Linux type the images
        // here use.
        assert_eq!(
            MbrPartitionType::from_code(0xEE),
            MbrPartitionType::Protective
        );
        assert!(MbrPartitionType::from_code(0xEE).is_protective());
        assert_eq!(
            MbrPartitionType::from_code(0x83),
            MbrPartitionType::LinuxFilesystem
        );
        assert_eq!(
            MbrPartitionType::from_code(0xEF),
            MbrPartitionType::EfiSystem
        );
    }

    #[test]
    fn an_unknown_byte_is_carried_rather_than_refused() {
        let other = MbrPartitionType::from_code(0x7F);
        assert_eq!(other, MbrPartitionType::Other(0x7F));
        assert_eq!(other.code(), 0x7F);
        assert_eq!(other.name(), "other");
        assert!(!other.is_protective());
    }
}
