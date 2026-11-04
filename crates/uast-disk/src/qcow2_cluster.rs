//! One cluster of a qcow2 image's virtual disk.

use serde::{Deserialize, Serialize};

use crate::Qcow2ClusterState;

/// One cluster, at the virtual address it answers for.
///
/// The address is the cluster's index on the virtual disk: an entry's position in
/// its table, plus the table's position in the level-1 table, is that index —
/// which is why it is not a byte offset and not a 512-byte sector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Qcow2Cluster {
    /// The first sector of the virtual disk this cluster answers for.
    pub virtual_cluster: u64,
    /// Where its bytes are.
    pub state: Qcow2ClusterState,
}

impl Qcow2Cluster {
    /// The first byte of the virtual disk this cluster answers for.
    pub fn virtual_byte(&self, cluster_bytes: u64) -> u64 {
        self.virtual_cluster.saturating_mul(cluster_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::Qcow2Cluster;
    use crate::Qcow2ClusterState;

    #[test]
    fn a_cluster_says_where_it_answers_and_what_it_holds() {
        // Entry 3 of a table of 64 KiB clusters answers for clusters 3 and up, but
        // the format counts virtual addresses in sectors.
        let cluster = Qcow2Cluster {
            virtual_cluster: 0,
            state: Qcow2ClusterState::Host {
                begin: 0x50000,
                end: 0x60000,
            },
        };

        assert_eq!(cluster.virtual_byte(65_536), 0);
        assert!(cluster.state.is_present());
    }
}
