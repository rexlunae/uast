//! One level-1 entry of a qcow2 image: a range of the virtual disk.

use serde::{Deserialize, Serialize};

use crate::Qcow2Cluster;

/// One level-1 entry and the clusters under it.
///
/// A level-1 entry points at a level-2 table, and that table holds one cluster's worth
/// of eight-byte entries — 8192 at the usual 64 KiB — so a region covers one *table's*
/// worth of the virtual disk. Only the clusters that differ from "unwritten" are kept:
/// a table mostly says "not here", and a node per unwritten cluster would say nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Qcow2Region {
    /// Where the entry sits in the level-1 table.
    pub index: u32,
    /// The file offset of the level-2 table, when the entry names one.
    pub table_offset: Option<u64>,
    /// How many of the table's clusters are unwritten, which is the default.
    pub unwritten: u32,
    /// The clusters that are not unwritten, in virtual order.
    pub clusters: Vec<Qcow2Cluster>,
}

impl Qcow2Region {
    /// How many clusters the region covers, written or not.
    pub fn clusters_total(&self) -> u32 {
        self.unwritten + self.clusters.len() as u32
    }

    /// How many clusters are held in this file, compressed or not.
    pub fn present(&self) -> usize {
        self.clusters
            .iter()
            .filter(|cluster| cluster.state.is_present())
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::Qcow2Region;
    use crate::{Qcow2Cluster, Qcow2ClusterState};

    #[test]
    fn a_region_counts_what_it_covers_and_what_it_holds() {
        let region = Qcow2Region {
            index: 0,
            table_offset: Some(0x40000),
            unwritten: 510,
            clusters: vec![
                Qcow2Cluster {
                    virtual_cluster: 0,
                    state: Qcow2ClusterState::Host { begin: 0, end: 1 },
                },
                Qcow2Cluster {
                    virtual_cluster: 1,
                    state: Qcow2ClusterState::Zero,
                },
            ],
        };

        assert_eq!(region.clusters_total(), 512);
        assert_eq!(region.present(), 1);
    }
}
