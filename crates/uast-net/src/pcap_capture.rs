use crate::{
    Demux, DissectorTable, LinkType, NetError, Next, PayloadReason, PcapRecord, TimeResolution,
    UnitWriter, dissector_table::payload,
};
use uast_core::{AttributeValue, ByteOrder, NodeType, Span, Tree, TreeBuilder, WireNode};

/// A pcap capture file: a 24-byte header, then each packet behind a 16-byte
/// record header.
///
/// pcap has no fixed byte order. The writer used its own, and the magic number
/// at the front is how a reader learns which: `A1 B2 C3 D4` read big end first
/// is a big-endian file, read little end first a little-endian one. Every
/// multi-byte header field depends on that, so the tree records it as the
/// capture's `byte_order`, and a link type that fixes no order of its own (BSD
/// loopback's address family) inherits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PcapCapture {
    /// The order the file was written in.
    pub byte_order: ByteOrder,
    /// Microseconds or nanoseconds.
    pub resolution: TimeResolution,
    /// The format version, 2.4 in every file written since 1998.
    pub version: (u16, u16),
    /// The most bytes of a packet the capture kept.
    pub snap_length: u32,
    /// The link type every packet begins with.
    pub link_type: LinkType,
    /// The packets, in file order.
    pub records: Vec<PcapRecord>,
    /// Where a last record that the file ends inside of begins, when it does:
    /// a capture cut off while it was being written.
    pub tail: Option<usize>,
    /// The length of the file this was read from. Every offset above is into
    /// those bytes, so `to_tree` refuses bytes of any other length.
    pub length: usize,
}

impl PcapCapture {
    /// The length of the file header.
    pub const HEADER: usize = 24;

    /// Reads a capture's header and finds its records.
    pub fn read(bytes: &[u8]) -> Result<Self, NetError> {
        if bytes.len() < Self::HEADER {
            return Err(NetError::Truncated {
                offset: 0,
                needed: Self::HEADER,
                available: bytes.len(),
            });
        }
        let magic = u32::from_be_bytes(bytes[0..4].try_into().expect("four bytes"));
        let (byte_order, resolution) = match magic {
            0xA1B2_C3D4 => (ByteOrder::Big, TimeResolution::MICROSECONDS),
            0xD4C3_B2A1 => (ByteOrder::Little, TimeResolution::MICROSECONDS),
            0xA1B2_3C4D => (ByteOrder::Big, TimeResolution::NANOSECONDS),
            0x4D3C_B2A1 => (ByteOrder::Little, TimeResolution::NANOSECONDS),
            _ => {
                return Err(NetError::Malformed(format!(
                    "magic {magic:08X} is not a pcap magic number"
                )));
            }
        };
        let u16_at = |offset: usize| read_u16(bytes, offset, byte_order);
        let u32_at = |offset: usize| read_u32(bytes, offset, byte_order);

        let mut records = Vec::new();
        let mut offset = Self::HEADER;
        let mut tail = None;
        while offset < bytes.len() {
            if bytes.len() - offset < PcapRecord::HEADER {
                tail = Some(offset);
                break;
            }
            let record = PcapRecord {
                offset,
                seconds: u32_at(offset),
                fraction: u32_at(offset + 4),
                captured: u32_at(offset + 8),
                original: u32_at(offset + 12),
            };
            let end = record.data().end;
            if end > bytes.len() {
                tail = Some(offset);
                break;
            }
            records.push(record);
            offset = end;
        }

        Ok(Self {
            byte_order,
            resolution,
            version: (u16_at(4), u16_at(6)),
            snap_length: u32_at(16),
            // The upper bits of the field say whether frames carry a check sequence.
            link_type: LinkType((u32_at(20) & 0xFFFF) as u16),
            records,
            tail,
            length: bytes.len(),
        })
    }

    /// The capture as a tree: its header, then each packet with its record header
    /// and its frame, read by the table from the link type down.
    pub fn to_tree(&self, bytes: &[u8], table: &DissectorTable) -> Result<Tree, NetError> {
        same_length(self.length, bytes)?;
        let mut builder = TreeBuilder::new();
        let mut children = Vec::with_capacity(self.records.len() + 2);

        let mut header = UnitWriter::new(&bytes[..Self::HEADER], 0, &mut builder, self.byte_order);
        header.field("magic", 0..4, header.u32(0)?)?;
        header.field("version_major", 4..6, header.u16(4)?)?;
        header.field("version_minor", 6..8, header.u16(6)?)?;
        header.field("reserved1", 8..12, header.u32(8)?)?;
        header.field("reserved2", 12..16, header.u32(12)?)?;
        header.field("snap_length", 16..20, header.u32(16)?)?;
        header.field("link_type", 20..24, header.u32(20)?)?;
        let fields = header.finish().header;
        children.push(builder.push(
            WireNode::Header.node_type(),
            span(0, Self::HEADER),
            Vec::new(),
            &fields,
        )?);

        let demux = if self.link_type == LinkType::RAW {
            Demux::IpVersion
        } else {
            Demux::LinkType(self.link_type)
        };
        let next = Next::Protocol(demux);
        for record in &self.records {
            let at = record.offset;
            let mut writer = UnitWriter::new(
                &bytes[at..at + PcapRecord::HEADER],
                at as u64,
                &mut builder,
                self.byte_order,
            );
            writer.field("seconds", 0..4, record.seconds)?;
            writer.field("fraction", 4..8, record.fraction)?;
            writer.field("captured_length", 8..12, record.captured)?;
            writer.field("original_length", 12..16, record.original)?;
            let fields = writer.finish().header;
            let mut packet = vec![builder.push(
                WireNode::Header.node_type(),
                span(at as u64, PcapRecord::HEADER),
                Vec::new(),
                &fields,
            )?];
            let data = record.data();
            if !data.is_empty() {
                packet.push(table.payload(
                    &mut builder,
                    &next,
                    &bytes[data.clone()],
                    data.start as u64,
                    self.link_type.frame_order().unwrap_or(self.byte_order),
                    1,
                )?);
            }
            children.push(builder.push(
                WireNode::Packet.node_type(),
                span(at as u64, data.end - at),
                self.link_type.packet_order(self.byte_order),
                &packet,
            )?);
        }
        if let Some(tail) = self.tail {
            children.push(payload(
                &mut builder,
                tail as u64,
                bytes.len() - tail,
                PayloadReason::Truncated,
                None,
                Some("the file ends inside this record".to_string()),
            )?);
        }

        let language = (
            "language".to_string(),
            AttributeValue::Text("code:pcap".to_string()),
        );
        let capture = builder.push(
            WireNode::Capture.node_type(),
            span(0, bytes.len()),
            vec![
                language.clone(),
                (
                    "byte_order".to_string(),
                    AttributeValue::Text(self.byte_order.name().to_string()),
                ),
            ],
            &children,
        )?;
        let root = builder.push(
            NodeType::ROOT,
            span(0, bytes.len()),
            vec![language],
            &[capture],
        )?;
        Ok(builder.finish(root)?)
    }
}

/// Refuses bytes other than those a capture was read from, whose offsets it holds.
pub(crate) fn same_length(length: usize, bytes: &[u8]) -> Result<(), NetError> {
    if bytes.len() == length {
        Ok(())
    } else {
        Err(NetError::Malformed(format!(
            "the capture was read from {length} bytes, not these {}",
            bytes.len()
        )))
    }
}

pub(crate) fn span(start: u64, len: usize) -> Span {
    Span::new(start, start + len as u64).expect("a length is not negative")
}

pub(crate) fn read_u16(bytes: &[u8], offset: usize, order: ByteOrder) -> u16 {
    order
        .read_u16(&bytes[offset..])
        .expect("the caller checked the length")
}

pub(crate) fn read_u32(bytes: &[u8], offset: usize, order: ByteOrder) -> u32 {
    order
        .read_u32(&bytes[offset..])
        .expect("the caller checked the length")
}
