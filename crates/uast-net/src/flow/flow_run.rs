use std::ops::Range;

/// A stretch of a reassembled stream with no bytes missing. A capture that
/// lost a segment splits its flow into runs; the stream holds only the bytes
/// that were seen, so each run says how many were lost before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowRun {
    /// Where the run is in the reassembled stream.
    pub stream: Range<usize>,
    /// How many bytes of the sequence space no packet carried before it.
    pub missing_before: u64,
}
