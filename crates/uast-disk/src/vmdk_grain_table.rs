//! One grain table of a sparse VMDK extent.

use serde::{Deserialize, Serialize};

use crate::VmdkGrain;

/// One grain table: the map for a run of `entries_per_table` grains.
///
/// The directory names where each table is, or zero when none of its grains was ever written,
/// in which case the table is absent and every grain it would map is unwritten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmdkGrainTable {
    /// The table's place in the directory.
    pub index: u32,
    /// Where the table is in the file, when the directory names one.
    pub begin: Option<u64>,
    /// Where the redundant copy is, when the extent keeps one.
    pub redundant_begin: Option<u64>,
    /// The grains the table maps to something, in disk order.
    pub grains: Vec<VmdkGrain>,
    /// How many of its grains were never written.
    pub unwritten: u64,
}

impl VmdkGrainTable {
    /// How many grains the table maps to bytes in the file.
    pub fn present(&self) -> usize {
        self.grains
            .iter()
            .filter(|grain| grain.state.is_present())
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::VmdkGrainTable;
    use crate::{VmdkGrain, VmdkGrainState};

    #[test]
    fn a_table_counts_what_it_does_not_list() {
        let table = VmdkGrainTable {
            index: 0,
            begin: Some(0x4000),
            redundant_begin: None,
            grains: vec![
                VmdkGrain {
                    index: 0,
                    state: VmdkGrainState::Present,
                    begin: Some(0x10000),
                    end: Some(0x20000),
                },
                VmdkGrain {
                    index: 1,
                    state: VmdkGrainState::Zero,
                    begin: None,
                    end: None,
                },
            ],
            unwritten: 510,
        };
        assert_eq!(table.present(), 1);
        assert_eq!(table.grains.len() as u64 + table.unwritten, 512);
    }
}
