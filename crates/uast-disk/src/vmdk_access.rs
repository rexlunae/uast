//! What a VMDK descriptor lets a reader do with an extent.

use serde::{Deserialize, Serialize};

/// The access an extent line grants: the first word of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VmdkAccess {
    /// Read and write.
    ReadWrite,
    /// Read only.
    ReadOnly,
    /// Neither: the extent is named but may not be opened.
    NoAccess,
}

impl VmdkAccess {
    /// The access a descriptor word names, when it names one.
    pub fn of_name(name: &str) -> Option<Self> {
        Some(match name {
            "RW" => Self::ReadWrite,
            "RDONLY" => Self::ReadOnly,
            "NOACCESS" => Self::NoAccess,
            _ => return None,
        })
    }

    /// The word the descriptor writes for this access.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ReadWrite => "RW",
            Self::ReadOnly => "RDONLY",
            Self::NoAccess => "NOACCESS",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VmdkAccess;

    #[test]
    fn the_three_accesses_round_trip_through_their_words() {
        for access in [
            VmdkAccess::ReadWrite,
            VmdkAccess::ReadOnly,
            VmdkAccess::NoAccess,
        ] {
            assert_eq!(VmdkAccess::of_name(access.name()), Some(access));
        }
        assert_eq!(VmdkAccess::of_name("rw"), None);
    }
}
