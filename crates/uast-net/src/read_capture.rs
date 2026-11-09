use crate::{DissectorTable, NetError, PcapCapture, PcapngCapture, SnoopCapture};
use uast_core::{FileFormat, Tree};

/// Reads a capture file of any format this crate knows, told apart by its
/// signature, into a tree whose frames the table reads.
pub fn read_capture(bytes: &[u8], table: &DissectorTable) -> Result<Tree, NetError> {
    match FileFormat::of_magic(bytes) {
        Some(FileFormat::Pcap) => PcapCapture::read(bytes)?.to_tree(bytes, table),
        Some(FileFormat::Pcapng) => PcapngCapture::read(bytes)?.to_tree(bytes, table),
        Some(FileFormat::Snoop) => SnoopCapture::read(bytes)?.to_tree(bytes, table),
        other => Err(NetError::Malformed(format!(
            "not a capture file: {}",
            other.map_or("no known signature".to_string(), |format| format!(
                "{format:?}"
            ))
        ))),
    }
}
