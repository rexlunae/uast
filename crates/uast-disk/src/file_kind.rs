//! What one entry of a filesystem is.

use serde::{Deserialize, Serialize};

/// The kind of thing an inode is: the seven POSIX file types.
///
/// Every Unix filesystem in the family names these seven and writes them differently: squashfs
/// as a type id (twice, basic and extended), ext4 as the top four bits of the mode and again as
/// a byte in each directory entry. The set is one closed set whoever writes it, so it is one
/// type and each format has its own constructor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FileKind {
    Directory,
    File,
    Symlink,
    BlockDevice,
    CharacterDevice,
    Fifo,
    Socket,
}

impl FileKind {
    /// The kind a squashfs inode type id names, and whether the id is the extended form.
    ///
    /// squashfs writes each kind twice, as a *basic* and an *extended* id, and the difference
    /// is how wide the fields are — not what the inode is — so the width is returned beside the
    /// kind rather than being a kind of its own.
    pub const fn from_squashfs_type(id: u16) -> Option<(Self, bool)> {
        let (base, extended) = match id {
            1..=7 => (id, false),
            8..=14 => (id - 7, true),
            _ => return None,
        };
        let kind = match base {
            1 => Self::Directory,
            2 => Self::File,
            3 => Self::Symlink,
            4 => Self::BlockDevice,
            5 => Self::CharacterDevice,
            6 => Self::Fifo,
            _ => Self::Socket,
        };
        Some((kind, extended))
    }

    /// The kind the type bits of a POSIX mode name.
    pub const fn from_mode(mode: u16) -> Option<Self> {
        Some(match mode & 0xF000 {
            0x4000 => Self::Directory,
            0x8000 => Self::File,
            0xA000 => Self::Symlink,
            0x6000 => Self::BlockDevice,
            0x2000 => Self::CharacterDevice,
            0x1000 => Self::Fifo,
            0xC000 => Self::Socket,
            _ => return None,
        })
    }

    /// The kind an ext2/3/4 directory entry's type byte names; `0` is "not recorded".
    pub const fn from_ext_entry_type(byte: u8) -> Option<Self> {
        Some(match byte {
            1 => Self::File,
            2 => Self::Directory,
            3 => Self::CharacterDevice,
            4 => Self::BlockDevice,
            5 => Self::Fifo,
            6 => Self::Socket,
            7 => Self::Symlink,
            _ => return None,
        })
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Directory => "directory",
            Self::File => "file",
            Self::Symlink => "symlink",
            Self::BlockDevice => "block_device",
            Self::CharacterDevice => "character_device",
            Self::Fifo => "fifo",
            Self::Socket => "socket",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FileKind;

    #[test]
    fn basic_and_extended_ids_name_the_same_kinds() {
        assert_eq!(
            FileKind::from_squashfs_type(1),
            Some((FileKind::Directory, false))
        );
        assert_eq!(
            FileKind::from_squashfs_type(8),
            Some((FileKind::Directory, true))
        );
        assert_eq!(
            FileKind::from_squashfs_type(9),
            Some((FileKind::File, true))
        );
        assert_eq!(
            FileKind::from_squashfs_type(7),
            Some((FileKind::Socket, false))
        );
        assert_eq!(FileKind::from_squashfs_type(15), None);
        assert_eq!(FileKind::from_squashfs_type(0), None);
        assert_eq!(FileKind::Symlink.name(), "symlink");
    }

    #[test]
    fn a_mode_and_a_directory_entry_name_the_same_kinds() {
        assert_eq!(FileKind::from_mode(0o100644), Some(FileKind::File));
        assert_eq!(FileKind::from_mode(0o040755), Some(FileKind::Directory));
        assert_eq!(FileKind::from_mode(0o120777), Some(FileKind::Symlink));
        assert_eq!(FileKind::from_mode(0o000644), None);
        assert_eq!(FileKind::from_ext_entry_type(2), Some(FileKind::Directory));
        assert_eq!(FileKind::from_ext_entry_type(7), Some(FileKind::Symlink));
        assert_eq!(FileKind::from_ext_entry_type(0), None);
    }
}
