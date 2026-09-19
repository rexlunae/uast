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
    Tmpfs,
    Nfs,
    Smb,
    Other(String),
}
