use std::ops::Range;

/// One packet record of a snoop file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SnoopRecord {
    /// Where the 24-byte record header begins in the file.
    pub offset: usize,
    /// How long the packet was on the wire.
    pub original: u32,
    /// How many bytes of it the file holds.
    pub included: u32,
    /// The whole record's length, header and padding included.
    pub length: u32,
    /// Packets dropped since the capture began.
    pub drops: u32,
    /// Seconds since the Unix epoch.
    pub seconds: u32,
    /// Microseconds into that second.
    pub microseconds: u32,
}

impl SnoopRecord {
    /// The length of a record header.
    pub const HEADER: usize = 24;

    /// The packet's bytes within the file.
    pub fn data(&self) -> Range<usize> {
        let start = self.offset + Self::HEADER;
        start..start + self.included as usize
    }

    /// The record's bytes within the file.
    pub fn range(&self) -> Range<usize> {
        self.offset..self.offset + self.length as usize
    }
}
