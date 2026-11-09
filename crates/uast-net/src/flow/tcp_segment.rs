use super::FlowKey;
use std::ops::Range;

/// What reassembly needs from one TCP segment in a capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TcpSegment {
    pub(crate) key: FlowKey,
    pub(crate) packet: usize,
    pub(crate) sequence: u32,
    pub(crate) syn: bool,
    pub(crate) fin: bool,
    pub(crate) reset: bool,
    /// The segment's data, as offsets into the capture.
    pub(crate) data: Range<usize>,
}
