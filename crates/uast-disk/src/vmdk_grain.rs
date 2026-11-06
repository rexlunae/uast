//! One grain of a sparse VMDK extent.

use serde::{Deserialize, Serialize};

use crate::VmdkGrainState;

/// One grain the grain tables map to something.
///
/// A grain is the unit a sparse extent allocates. Grains that were never written are not
/// listed one by one — a 1 TB disk has sixteen million of them — but counted on their table;
/// what is listed is every grain that has a place in the file or is explicitly zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmdkGrain {
    /// The grain's number on the disk: its first byte is this times the grain size.
    pub index: u64,
    pub state: VmdkGrainState,
    /// Where the grain's bytes begin in the file, when it is in the file.
    ///
    /// For a compressed grain this is where its stream's data begins, after the marker.
    pub begin: Option<u64>,
    /// Where they end.
    pub end: Option<u64>,
}

impl VmdkGrain {
    /// The file range the grain occupies, when it is in this file.
    pub fn range(&self) -> Option<(u64, u64)> {
        match (self.begin, self.end) {
            (Some(begin), Some(end)) => Some((begin, end)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VmdkGrain;
    use crate::VmdkGrainState;

    #[test]
    fn a_zero_grain_names_no_range() {
        let zero = VmdkGrain {
            index: 7,
            state: VmdkGrainState::Zero,
            begin: None,
            end: None,
        };
        assert_eq!(zero.range(), None);

        let present = VmdkGrain {
            state: VmdkGrainState::Present,
            begin: Some(0x10000),
            end: Some(0x20000),
            ..zero
        };
        assert_eq!(present.range(), Some((0x10000, 0x20000)));
    }
}
