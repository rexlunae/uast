//! What one squashfs inode is.

use serde::{Deserialize, Serialize};

/// The kind of thing an inode is.
///
/// The format writes each kind twice, as a *basic* and an *extended* type id, and the
/// difference is how wide the fields are and whether an xattr index is present — not what the
/// inode is. So the kind is this type and the width is a separate flag on the inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SquashfsInodeKind {
    Directory,
    File,
    Symlink,
    BlockDevice,
    CharacterDevice,
    Fifo,
    Socket,
}

impl SquashfsInodeKind {
    /// The kind a type id names, and whether the id is the extended form.
    pub const fn from_type(id: u16) -> Option<(Self, bool)> {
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
    use super::SquashfsInodeKind;

    #[test]
    fn basic_and_extended_ids_name_the_same_kinds() {
        assert_eq!(
            SquashfsInodeKind::from_type(1),
            Some((SquashfsInodeKind::Directory, false))
        );
        assert_eq!(
            SquashfsInodeKind::from_type(8),
            Some((SquashfsInodeKind::Directory, true))
        );
        assert_eq!(
            SquashfsInodeKind::from_type(9),
            Some((SquashfsInodeKind::File, true))
        );
        assert_eq!(
            SquashfsInodeKind::from_type(7),
            Some((SquashfsInodeKind::Socket, false))
        );
        assert_eq!(SquashfsInodeKind::from_type(15), None);
        assert_eq!(SquashfsInodeKind::from_type(0), None);
        assert_eq!(SquashfsInodeKind::Symlink.name(), "symlink");
    }
}
