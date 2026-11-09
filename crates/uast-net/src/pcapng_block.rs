use crate::{PcapngBlockKind, PcapngInterfaceId};
use std::ops::Range;

/// One block of a pcapng section: where it is, what it is, and for a packet
/// block, which interface and when.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PcapngBlock {
    /// The block's bytes in the file, both length fields included.
    pub range: Range<usize>,
    /// What the block is.
    pub kind: PcapngBlockKind,
    /// The interface a packet block names; always 0 for a simple packet block.
    pub interface: Option<PcapngInterfaceId>,
    /// A packet block's 64-bit timestamp, in its interface's units.
    pub timestamp: Option<u64>,
    /// A packet block's captured bytes in the file.
    pub data: Option<Range<usize>>,
    /// How long the packet was on the wire.
    pub original: Option<u32>,
}
