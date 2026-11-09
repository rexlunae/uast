use crate::{PcapngBlock, PcapngInterface};
use std::ops::Range;
use uast_core::ByteOrder;

/// One section of a pcapng file: a section header and the blocks up to the
/// next one. Each section states its own byte order, so one file can hold
/// sections written on machines of both kinds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PcapngSection {
    /// The section's bytes in the file, its header block included.
    pub range: Range<usize>,
    /// The order its byte-order magic says it is written in.
    pub byte_order: ByteOrder,
    /// The format version, 1.0 in practice.
    pub version: (u16, u16),
    /// Its interfaces, in the order their description blocks appear.
    pub interfaces: Vec<PcapngInterface>,
    /// Its blocks after the section header, in file order.
    pub blocks: Vec<PcapngBlock>,
}
