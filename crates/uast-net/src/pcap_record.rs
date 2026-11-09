use crate::TimeResolution;
use std::ops::Range;

/// One packet record of a pcap file: where it is, when it was captured, and how
/// much of the packet the file kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PcapRecord {
    /// Where the 16-byte record header begins in the file.
    pub offset: usize,
    /// Seconds since the Unix epoch.
    pub seconds: u32,
    /// Microseconds or nanoseconds into that second, as the file's magic says.
    pub fraction: u32,
    /// How many bytes of the packet the file holds.
    pub captured: u32,
    /// How long the packet was on the wire; more than `captured` when the
    /// capture kept only the first bytes of each packet.
    pub original: u32,
}

impl PcapRecord {
    /// The length of a record header.
    pub const HEADER: usize = 16;

    /// The packet's bytes within the file.
    pub fn data(&self) -> Range<usize> {
        let start = self.offset + Self::HEADER;
        start..start + self.captured as usize
    }

    /// The capture time, in nanoseconds since the Unix epoch.
    pub fn timestamp_ns(&self, resolution: TimeResolution) -> Option<u64> {
        let seconds = u64::from(self.seconds).checked_mul(1_000_000_000)?;
        seconds.checked_add(resolution.nanoseconds(self.fraction.into())?)
    }
}
