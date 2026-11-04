//! Where one cluster of a virtual disk lives.

use serde::{Deserialize, Serialize};

/// Where the bytes of one cluster are.
///
/// The format's whole purpose is this question: a virtual disk is described by a
/// table that says, per cluster, whether the bytes are in this file, compressed in
/// this file, absent because they are zeros, or absent because the image this one
/// was built from holds them.
///
/// Two of those cases are facts no earlier dialect could state: a **region that is
/// not in the file** (an unwritten cluster reads as zeros), and one that resolves
/// **through another file** (a backing file supplies the cluster at the same
/// virtual address, so the chain inherits rather than nests).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Qcow2ClusterState {
    /// Stored in this file, uncompressed: the bytes are this range.
    Host { begin: u64, end: u64 },
    /// Stored in this file as a compressed stream: the bytes are this range, and
    /// the cluster's length in the file is not its length on the disk.
    Compressed { begin: u64, end: u64 },
    /// Explicitly zero: the cluster is allocated and holds nothing.
    Zero,
    /// Not written here. The backing file supplies it, `level` steps up the chain,
    /// or it reads as zeros when the image has no backing file.
    Backing { level: u32 },
}

impl Qcow2ClusterState {
    /// The file range the cluster's bytes occupy, when they are in this file.
    pub fn range(&self) -> Option<(u64, u64)> {
        match self {
            Self::Host { begin, end } | Self::Compressed { begin, end } => Some((*begin, *end)),
            Self::Zero | Self::Backing { .. } => None,
        }
    }

    /// Whether the cluster's bytes are in this file at all.
    pub fn is_present(&self) -> bool {
        self.range().is_some()
    }

    /// The canonical name, which is the text the tree carries.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Host { .. } => "host",
            Self::Compressed { .. } => "compressed",
            Self::Zero => "zero",
            Self::Backing { .. } => "backing",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Qcow2ClusterState;

    #[test]
    fn only_the_states_in_this_file_have_a_range() {
        let host = Qcow2ClusterState::Host {
            begin: 0x50000,
            end: 0x60000,
        };
        assert_eq!(host.range(), Some((0x50000, 0x60000)));
        assert!(host.is_present());
        assert_eq!(host.name(), "host");

        // A sparse cluster is allocated and holds nothing; an unwritten one is
        // somebody else's.
        assert_eq!(Qcow2ClusterState::Zero.range(), None);
        assert!(!Qcow2ClusterState::Zero.is_present());
        assert_eq!(Qcow2ClusterState::Zero.name(), "zero");
        assert_eq!(Qcow2ClusterState::Backing { level: 1 }.range(), None);
        assert_eq!(Qcow2ClusterState::Backing { level: 1 }.name(), "backing");
    }
}
