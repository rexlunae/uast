use crate::{LinkType, TimeResolution};

/// One interface a pcapng section describes. Packets name their interface by
/// its position among the section's interface description blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PcapngInterface {
    /// The link type its packets begin with.
    pub link_type: LinkType,
    /// The most bytes of a packet it kept; 0 for no limit.
    pub snap_length: u32,
    /// How finely its timestamps count, from its `if_tsresol` option.
    pub resolution: TimeResolution,
}
