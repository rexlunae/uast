//! An ext2/ext3 block map, walked into runs as it is read.

use crate::Ext4Extent;

/// Where a walk over a block map is, and the runs it has found.
pub(crate) struct BlockWalk {
    /// How many logical blocks the file's length covers.
    pub(crate) wanted: u64,
    /// The logical block the next pointer names.
    pub(crate) logical: u64,
    pub(crate) runs: Vec<Ext4Extent>,
}

impl BlockWalk {
    /// Whether every block the file's length covers has been named.
    pub(crate) fn done(&self) -> bool {
        self.logical >= self.wanted
    }

    /// Moves past `blocks` blocks of hole.
    pub(crate) fn skip(&mut self, blocks: u64) {
        self.logical = self.logical.saturating_add(blocks).min(self.wanted);
    }

    /// The next logical block is at `physical`, or a hole when that is zero.
    pub(crate) fn data(&mut self, physical: u32) {
        if self.done() {
            return;
        }
        let logical = u32::try_from(self.logical).unwrap_or(u32::MAX);
        self.logical += 1;
        if physical == 0 {
            return;
        }
        if let Some(last) = self.runs.last_mut()
            && last.logical + last.length == logical
            && last.physical + u64::from(last.length) == u64::from(physical)
        {
            last.length += 1;
            return;
        }
        self.runs.push(Ext4Extent {
            logical,
            physical: u64::from(physical),
            length: 1,
            initialized: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::BlockWalk;

    #[test]
    fn contiguous_blocks_merge_and_holes_only_move_on() {
        let mut walk = BlockWalk {
            wanted: 1 << 30,
            logical: 0,
            runs: Vec::new(),
        };
        walk.data(100);
        walk.data(101);
        walk.data(0);
        walk.skip(1 << 20);
        walk.data(500);
        assert_eq!(walk.runs.len(), 2);
        assert_eq!((walk.runs[0].logical, walk.runs[0].length), (0, 2));
        assert_eq!(walk.runs[1].logical, 3 + (1 << 20));

        walk.skip(u64::MAX);
        assert!(walk.done());
        walk.data(900);
        assert_eq!(walk.runs.len(), 2, "nothing past the file's length");
    }
}
