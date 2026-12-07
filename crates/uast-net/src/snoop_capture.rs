use crate::pcap_capture::{read_u32, span};
use crate::{
    Demux, DissectorTable, FieldValue, NetError, Next, PayloadReason, SnoopDatalink, SnoopRecord,
    UnitWriter, dissector_table::payload,
};
use uast_core::{AttributeKey, AttributeValue, ByteOrder, NodeType, Tree, TreeBuilder, WireNode};

/// A Sun snoop capture (RFC 1761): the format Solaris's `snoop` wrote, obsolete
/// since Solaris 11 moved to pcap.
///
/// Unlike pcap it fixes its byte order, big-endian as SPARC was, so the tree
/// states none; and it names link layers by its own datalink codes rather than
/// the tcpdump registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnoopCapture {
    /// The format version, 2 in every file RFC 1761 describes.
    pub version: u32,
    /// The datalink code every packet begins with.
    pub datalink: SnoopDatalink,
    /// The packets, in file order.
    pub records: Vec<SnoopRecord>,
    /// Where a last record that the file ends inside of begins, when it does.
    pub tail: Option<usize>,
}

impl SnoopCapture {
    /// The length of the file header.
    pub const HEADER: usize = 16;

    const ORDER: ByteOrder = ByteOrder::Big;

    /// Reads a capture's header and finds its records.
    pub fn read(bytes: &[u8]) -> Result<Self, NetError> {
        if bytes.len() < Self::HEADER {
            return Err(NetError::Truncated {
                offset: 0,
                needed: Self::HEADER,
                available: bytes.len(),
            });
        }
        if &bytes[..8] != b"snoop\0\0\0" {
            return Err(NetError::Malformed("not a snoop file".to_string()));
        }
        let u32_at = |offset: usize| read_u32(bytes, offset, Self::ORDER);
        let mut records = Vec::new();
        let mut offset = Self::HEADER;
        let mut tail = None;
        while offset < bytes.len() {
            if bytes.len() - offset < SnoopRecord::HEADER {
                tail = Some(offset);
                break;
            }
            let record = SnoopRecord {
                offset,
                original: u32_at(offset),
                included: u32_at(offset + 4),
                length: u32_at(offset + 8),
                drops: u32_at(offset + 12),
                seconds: u32_at(offset + 16),
                microseconds: u32_at(offset + 20),
            };
            let end = record.range().end;
            if (record.length as usize) < SnoopRecord::HEADER + record.included as usize {
                return Err(NetError::Malformed(format!(
                    "record at {offset} is shorter than the packet it holds"
                )));
            }
            if end > bytes.len() {
                tail = Some(offset);
                break;
            }
            records.push(record);
            offset = end;
        }
        Ok(Self {
            version: u32_at(8),
            datalink: SnoopDatalink(u32_at(12)),
            records,
            tail,
        })
    }

    /// The capture as a tree: its header, then each packet with its record header
    /// and its frame, read by the table from the datalink down.
    pub fn to_tree(&self, bytes: &[u8], table: &DissectorTable) -> Result<Tree, NetError> {
        // Every offset above is into the bytes this was read from: refuse any
        // others, rather than index into them.
        if Self::read(bytes)? != *self {
            return Err(NetError::Malformed(
                "these are not the bytes the capture was read from".to_string(),
            ));
        }
        let mut builder = TreeBuilder::new();
        let mut children = Vec::new();
        let mut header = UnitWriter::new(&bytes[..Self::HEADER], 0, &mut builder, Self::ORDER);
        header.field("magic", 0..8, "snoop")?;
        header.field("version", 8..12, self.version)?;
        header.field("datalink", 12..16, self.datalink.0)?;
        let fields = header.finish().header;
        children.push(builder.push(
            WireNode::Header.node_type(),
            span(0, Self::HEADER),
            Vec::new(),
            &fields,
        )?);

        let next = match self.datalink.protocol() {
            Some(grammar) => Next::Protocol(Demux::Grammar(grammar)),
            None => Next::Opaque(PayloadReason::Unknown),
        };
        for record in &self.records {
            let at = record.offset;
            let mut writer =
                UnitWriter::new(&bytes[record.range()], at as u64, &mut builder, Self::ORDER);
            writer.field("original_length", 0..4, record.original)?;
            writer.field("included_length", 4..8, record.included)?;
            writer.field("record_length", 8..12, record.length)?;
            writer.field("cumulative_drops", 12..16, record.drops)?;
            writer.field("seconds", 16..20, record.seconds)?;
            writer.field("microseconds", 20..24, record.microseconds)?;
            let padding = SnoopRecord::HEADER + record.included as usize..record.length as usize;
            if !padding.is_empty() {
                writer.trailer("padding", padding, FieldValue::Unsigned(0))?;
            }
            let parts = writer.finish();
            let mut packet = vec![builder.push(
                WireNode::Header.node_type(),
                span(at as u64, SnoopRecord::HEADER),
                Vec::new(),
                &parts.header,
            )?];
            let data = record.data();
            if !data.is_empty() {
                packet.push(table.payload(
                    &mut builder,
                    &next,
                    &bytes[data.clone()],
                    data.start as u64,
                    Self::ORDER,
                    1,
                )?);
            }
            packet.extend(parts.trailer);
            children.push(builder.push(
                WireNode::Packet.node_type(),
                span(at as u64, record.length as usize),
                Vec::new(),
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
            AttributeKey::Language.into(),
            AttributeValue::Text("code:snoop".to_string()),
        );
        let capture = builder.push(
            WireNode::Capture.node_type(),
            span(0, bytes.len()),
            vec![language.clone()],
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
