use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileSystemKind {
    Ext,
    Btrfs,
    Xfs,
    Zfs,
    Apfs,
    HfsPlus,
    Ntfs,
    Fat,
    Exfat,
    /// The ISO 9660 filesystem of an optical disc image.
    Iso9660,
    /// The compressed, read-only squashfs filesystem.
    Squashfs,
    Tmpfs,
    Nfs,
    Smb,
    Other(String),
}
