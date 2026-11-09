use std::ops::Range;

/// Bytes of a reassembled stream and the packet they came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowPiece {
    /// The packet's position in the capture, counting from 0.
    pub packet: usize,
    /// Where the bytes are in the reassembled stream.
    pub stream: Range<usize>,
    /// Where the bytes are in the capture.
    pub capture: Range<usize>,
}
