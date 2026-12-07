use crate::pcap_capture::{read_u16, read_u32, span};
use crate::{
    Demux, DissectorTable, FieldValue, LinkType, NetError, Next, PayloadReason, PcapngBlock,
    PcapngBlockKind, PcapngInterface, PcapngInterfaceId, PcapngSection, TimeResolution, UnitWriter,
    dissector_table::payload,
};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::ops::Range;
use uast_core::{
    AttributeKey, AttributeValue, ByteOrder, NodeId, NodeType, Tree, TreeBuilder, WireNode,
};

/// A pcapng capture file: sections of blocks, each section in the byte order
/// its header states.
///
/// A section header block's type, `0A 0D 0D 0A`, reads the same either way
/// round; the byte-order magic `1A2B3C4D` after its length is what says which
/// order the section was written in. Sections are independent, so a file
/// concatenated from captures taken on different machines holds sections of
/// both orders, and the tree records `byte_order` on each section, not the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PcapngCapture {
    /// The sections, in file order.
    pub sections: Vec<PcapngSection>,
    /// Where a last block that the file ends inside of begins, when it does.
    pub tail: Option<usize>,
}

/// The section header block's type.
const SECTION_HEADER: [u8; 4] = [0x0A, 0x0D, 0x0D, 0x0A];

/// Option codes whose values are UTF-8 text, by block kind; code 1, a comment,
/// is text in every block.
fn text_option(kind: PcapngBlockKind, code: u16) -> bool {
    code == 1
        || matches!(
            (kind, code),
            (PcapngBlockKind::SectionHeader, 2..=4)
                | (PcapngBlockKind::InterfaceDescription, 2 | 3 | 12)
                // ns_dnsname: the DNS server's name.
                | (PcapngBlockKind::NameResolution, 2)
        )
}

impl PcapngCapture {
    /// Reads a capture's sections and finds their blocks.
    pub fn read(bytes: &[u8]) -> Result<Self, NetError> {
        let mut sections: Vec<PcapngSection> = Vec::new();
        let mut offset = 0;
        let mut tail = None;
        while offset < bytes.len() {
            if bytes.len() - offset < 12 {
                tail = Some(offset);
                break;
            }
            if bytes[offset..offset + 4] == SECTION_HEADER {
                let magic = u32::from_be_bytes(bytes[offset + 8..offset + 12].try_into().unwrap());
                let order = match magic {
                    0x1A2B_3C4D => ByteOrder::Big,
                    0x4D3C_2B1A => ByteOrder::Little,
                    _ => {
                        return Err(NetError::Malformed(format!(
                            "section at {offset} has byte-order magic {magic:08X}"
                        )));
                    }
                };
                let Some(end) = block_end(bytes, offset, order, 28)? else {
                    tail = Some(offset);
                    break;
                };
                if let Some(last) = sections.last_mut() {
                    last.range.end = offset;
                }
                sections.push(PcapngSection {
                    range: offset..end,
                    byte_order: order,
                    version: (
                        read_u16(bytes, offset + 12, order),
                        read_u16(bytes, offset + 14, order),
                    ),
                    interfaces: Vec::new(),
                    blocks: Vec::new(),
                });
                offset = end;
                continue;
            }
            let Some(section) = sections.last_mut() else {
                return Err(NetError::Malformed(
                    "a pcapng file must open with a section header block".to_string(),
                ));
            };
            let order = section.byte_order;
            let Some(end) = block_end(bytes, offset, order, 12)? else {
                tail = Some(offset);
                break;
            };
            let block = read_block(bytes, offset..end, order, section)?;
            section.blocks.push(block);
            section.range.end = end;
            offset = end;
        }
        if sections.is_empty() {
            return Err(NetError::Truncated {
                offset: 0,
                needed: 28,
                available: bytes.len(),
            });
        }
        Ok(Self { sections, tail })
    }

    /// The capture as a tree: each section, each block in it, and each packet's
    /// frame read by the table from its interface's link type down.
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
        for section in &self.sections {
            children.push(write_section(&mut builder, bytes, section, table)?);
        }
        if let Some(tail) = self.tail {
            children.push(payload(
                &mut builder,
                tail as u64,
                bytes.len() - tail,
                PayloadReason::Truncated,
                None,
                Some("the file ends inside this block".to_string()),
            )?);
        }
        let capture = builder.push(
            WireNode::Capture.node_type(),
            span(0, bytes.len()),
            vec![language()],
            &children,
        )?;
        let root = builder.push(
            NodeType::ROOT,
            span(0, bytes.len()),
            vec![language()],
            &[capture],
        )?;
        Ok(builder.finish(root)?)
    }
}

fn language() -> (String, AttributeValue) {
    (
        AttributeKey::Language.into(),
        AttributeValue::Text("code:pcapng".to_string()),
    )
}

/// Where the block at `offset` ends, or `None` when the file ends first. Its
/// length must be a multiple of four, at least `minimum`, and repeated at its end.
fn block_end(
    bytes: &[u8],
    offset: usize,
    order: ByteOrder,
    minimum: usize,
) -> Result<Option<usize>, NetError> {
    let length = read_u32(bytes, offset + 4, order) as usize;
    if length < minimum || !length.is_multiple_of(4) {
        return Err(NetError::Malformed(format!(
            "block at {offset} has length {length}"
        )));
    }
    let Some(end) = offset.checked_add(length).filter(|&end| end <= bytes.len()) else {
        return Ok(None);
    };
    let repeated = read_u32(bytes, end - 4, order) as usize;
    if repeated != length {
        return Err(NetError::Malformed(format!(
            "block at {offset} says {length} bytes at its start and {repeated} at its end"
        )));
    }
    Ok(Some(end))
}

fn read_block(
    bytes: &[u8],
    range: Range<usize>,
    order: ByteOrder,
    section: &mut PcapngSection,
) -> Result<PcapngBlock, NetError> {
    let at = range.start;
    let body_end = range.end - 4;
    let need = |len: usize| {
        if at + len > body_end {
            Err(NetError::Malformed(format!(
                "block at {at} is too short for its fields"
            )))
        } else {
            Ok(())
        }
    };
    let u32_at = |offset: usize| read_u32(bytes, at + offset, order);
    let kind = PcapngBlockKind::of(u32_at(0));
    let mut block = PcapngBlock {
        range: range.clone(),
        kind,
        interface: None,
        timestamp: None,
        data: None,
        original: None,
    };
    let timestamp = |high: usize| (u64::from(u32_at(high)) << 32) | u64::from(u32_at(high + 4));
    match kind {
        PcapngBlockKind::InterfaceDescription => {
            need(16)?;
            let mut resolution = TimeResolution::MICROSECONDS;
            for option in options(bytes, at + 16..body_end, order)? {
                if option.code == 9 && option.value.len() == 1 {
                    resolution = TimeResolution::of_tsresol(bytes[option.value.start]);
                }
            }
            section.interfaces.push(PcapngInterface {
                link_type: LinkType(read_u16(bytes, at + 8, order)),
                snap_length: u32_at(12),
                resolution,
            });
        }
        PcapngBlockKind::EnhancedPacket => {
            need(28)?;
            let captured = u32_at(20) as usize;
            need(28 + captured)?;
            block.interface = Some(PcapngInterfaceId(u32_at(8)));
            block.timestamp = Some(timestamp(12));
            block.data = Some(at + 28..at + 28 + captured);
            block.original = Some(u32_at(24));
        }
        PcapngBlockKind::Packet => {
            need(28)?;
            let captured = u32_at(20) as usize;
            need(28 + captured)?;
            block.interface = Some(PcapngInterfaceId(read_u16(bytes, at + 8, order).into()));
            block.timestamp = Some(timestamp(12));
            block.data = Some(at + 28..at + 28 + captured);
            block.original = Some(u32_at(24));
        }
        PcapngBlockKind::SimplePacket => {
            need(12)?;
            let original = u32_at(8);
            let snap = section
                .interfaces
                .first()
                .map_or(0, |iface| iface.snap_length);
            let mut captured = original as usize;
            if snap != 0 {
                captured = captured.min(snap as usize);
            }
            captured = captured.min(body_end - (at + 12));
            block.interface = Some(PcapngInterfaceId(0));
            block.data = Some(at + 12..at + 12 + captured);
            block.original = Some(original);
        }
        _ => {}
    }
    Ok(block)
}

/// One option: its code and where its value is.
struct PcapngOption {
    start: usize,
    code: u16,
    value: Range<usize>,
    end: usize,
}

/// The options in `range`: a code, a length, the value padded to four bytes,
/// to the end-of-options marker or the end of the range.
fn options(
    bytes: &[u8],
    range: Range<usize>,
    order: ByteOrder,
) -> Result<Vec<PcapngOption>, NetError> {
    let mut found = Vec::new();
    let mut offset = range.start;
    while offset + 4 <= range.end {
        let code = read_u16(bytes, offset, order);
        let length = read_u16(bytes, offset + 2, order) as usize;
        let value = offset + 4..offset + 4 + length;
        let end = offset + 4 + length.div_ceil(4) * 4;
        if end > range.end {
            return Err(NetError::Malformed(format!(
                "option {code} at {offset} runs past its block"
            )));
        }
        found.push(PcapngOption {
            start: offset,
            code,
            value,
            end,
        });
        offset = end;
        if code == 0 {
            break;
        }
    }
    Ok(found)
}

fn write_section(
    builder: &mut TreeBuilder,
    bytes: &[u8],
    section: &PcapngSection,
    table: &DissectorTable,
) -> Result<NodeId, NetError> {
    let order = section.byte_order;
    let header_end = section
        .blocks
        .first()
        .map_or(section.range.end, |block| block.range.start);
    let mut children = vec![write_block(
        builder,
        bytes,
        section.range.start..header_end,
        PcapngBlockKind::SectionHeader,
        None,
        order,
        section,
        table,
    )?];
    for block in &section.blocks {
        children.push(write_block(
            builder,
            bytes,
            block.range.clone(),
            block.kind,
            Some(block),
            order,
            section,
            table,
        )?);
    }
    Ok(builder.push(
        WireNode::Unit.node_type(),
        span(section.range.start as u64, section.range.len()),
        vec![
            language(),
            (
                AttributeKey::ByteOrder.into(),
                AttributeValue::Text(order.name().to_string()),
            ),
        ],
        &children,
    )?)
}

#[allow(clippy::too_many_arguments)]
fn write_block(
    builder: &mut TreeBuilder,
    bytes: &[u8],
    range: Range<usize>,
    kind: PcapngBlockKind,
    block: Option<&PcapngBlock>,
    order: ByteOrder,
    section: &PcapngSection,
    table: &DissectorTable,
) -> Result<NodeId, NetError> {
    let base = range.start;
    let block_bytes = &bytes[range.clone()];
    let body_end = block_bytes.len() - 4;
    let mut writer = UnitWriter::new(block_bytes, base as u64, builder, order);
    writer.field("block_type", 0..4, writer.u32(0)?)?;
    writer.field("block_length", 4..8, writer.u32(4)?)?;

    // Fixed fields, and where the options (or opaque body) start.
    let mut body_start = 8;
    let mut data = None;
    match kind {
        PcapngBlockKind::SectionHeader => {
            writer.field("byte_order_magic", 8..12, writer.u32(8)?)?;
            writer.field("version_major", 12..14, writer.u16(12)?)?;
            writer.field("version_minor", 14..16, writer.u16(14)?)?;
            writer.field("section_length", 16..24, writer.u64(16)?)?;
            body_start = 24;
        }
        PcapngBlockKind::InterfaceDescription => {
            writer.field("link_type", 8..10, writer.u16(8)?)?;
            writer.field("reserved", 10..12, writer.u16(10)?)?;
            writer.field("snap_length", 12..16, writer.u32(12)?)?;
            body_start = 16;
        }
        PcapngBlockKind::EnhancedPacket | PcapngBlockKind::Packet => {
            if kind == PcapngBlockKind::EnhancedPacket {
                writer.field("interface_id", 8..12, writer.u32(8)?)?;
            } else {
                writer.field("interface_id", 8..10, writer.u16(8)?)?;
                writer.field("drops", 10..12, writer.u16(10)?)?;
            }
            writer.field("timestamp_high", 12..16, writer.u32(12)?)?;
            writer.field("timestamp_low", 16..20, writer.u32(16)?)?;
            writer.field("captured_length", 20..24, writer.u32(20)?)?;
            writer.field("original_length", 24..28, writer.u32(24)?)?;
            body_start = 28;
            data = block.and_then(|block| block.data.clone());
        }
        PcapngBlockKind::SimplePacket => {
            writer.field("original_length", 8..12, writer.u32(8)?)?;
            body_start = 12;
            data = block.and_then(|block| block.data.clone());
        }
        PcapngBlockKind::InterfaceStatistics => {
            writer.field("interface_id", 8..12, writer.u32(8)?)?;
            writer.field("timestamp_high", 12..16, writer.u32(12)?)?;
            writer.field("timestamp_low", 16..20, writer.u32(16)?)?;
            body_start = 20;
        }
        PcapngBlockKind::NameResolution => {
            body_start = name_records(&mut writer, body_end)?;
        }
        PcapngBlockKind::DecryptionSecrets => {
            body_start = secrets(&mut writer, body_end)?;
        }
        _ => {}
    }

    // A packet's bytes, padded to four, come before its options.
    let mut after_data = body_start;
    if let Some(data) = &data {
        after_data = (data.end - base).div_ceil(4) * 4;
        after_data = after_data.min(body_end);
        let padding = data.end - base..after_data;
        if !padding.is_empty() {
            writer.trailer("padding", padding, FieldValue::Unsigned(0))?;
        }
    }

    let has_options = !matches!(kind, PcapngBlockKind::Custom | PcapngBlockKind::Other(_));
    let mut opaque = None;
    if has_options {
        for option in options(block_bytes, after_data..body_end, order)? {
            let mut fields = vec![
                writer.make_field("code", option.start..option.start + 2, option.code)?,
                writer.make_field(
                    "length",
                    option.start + 2..option.start + 4,
                    option.value.len() as u16,
                )?,
            ];
            if !option.value.is_empty() {
                let value = option_value(&writer, kind, option.code, option.value.clone())?;
                fields.push(writer.make_field("value", option.value.clone(), value)?);
            }
            if option.value.end < option.end {
                fields.push(writer.make_field(
                    "padding",
                    option.value.end..option.end,
                    FieldValue::Unsigned(0),
                )?);
            }
            writer.option(option.code, option.start..option.end, &fields)?;
        }
    } else if after_data < body_end {
        opaque = Some(after_data..body_end);
    }
    let options_end = writer
        .options_range_end()
        .unwrap_or(after_data)
        .max(after_data);
    if options_end < body_end && opaque.is_none() {
        opaque = Some(options_end..body_end);
    }
    writer.trailer(
        "block_length",
        body_end..block_bytes.len(),
        writer.u32(body_end)?,
    )?;
    writer.attribute("block", kind.name());

    let parts = writer.finish();
    let mut children = Vec::new();
    let header_span = span(base as u64, body_start);
    children.push(builder.push(
        WireNode::Header.node_type(),
        header_span,
        Vec::new(),
        &parts.header,
    )?);
    let mut trailer = parts.trailer.into_iter();
    let link = block
        .and_then(|block| block.interface)
        .and_then(|id| section.interfaces.get(id.index()))
        .map(|iface| iface.link_type);
    if let Some(data) = data {
        if !data.is_empty() {
            let next = match link {
                Some(LinkType::RAW) => Next::Protocol(Demux::IpVersion),
                Some(link) => Next::Protocol(Demux::LinkType(link)),
                None => Next::Opaque(PayloadReason::Unknown),
            };
            children.push(table.frame(
                builder,
                &next,
                &bytes[data.clone()],
                data.start as u64,
                link.and_then(LinkType::frame_order).unwrap_or(order),
                order,
                1,
            )?);
        }
        if data.end - base < after_data {
            children.extend(trailer.next());
        }
    }
    if let Some(range) = parts.options_range {
        children.push(builder.push(
            WireNode::Options.node_type(),
            span((base + range.start) as u64, range.len()),
            Vec::new(),
            &parts.options,
        )?);
    }
    if let Some(range) = opaque {
        children.push(payload(
            builder,
            (base + range.start) as u64,
            range.len(),
            PayloadReason::Data,
            None,
            None,
        )?);
    }
    children.extend(trailer);

    let node_kind = if kind.carries_packet() {
        WireNode::Packet
    } else {
        WireNode::Unit
    };
    let mut attributes = parts.attributes;
    if node_kind == WireNode::Unit {
        attributes.push(language());
    }
    Ok(builder.push(
        node_kind.node_type(),
        span(base as u64, block_bytes.len()),
        attributes,
        &children,
    )?)
}

/// A name resolution block's records, each an address and the names it
/// resolves to, up to and including the end record; returns where the
/// block's options begin.
fn name_records(writer: &mut UnitWriter<'_>, body_end: usize) -> Result<usize, NetError> {
    let mut at = 8;
    loop {
        let kind = writer.u16(at)?;
        let length = usize::from(writer.u16(at + 2)?);
        let value = at + 4..at + 4 + length;
        let padded = at + 4 + length.div_ceil(4) * 4;
        if padded > body_end {
            return Err(NetError::Malformed(format!(
                "name resolution record at {at} runs past its block"
            )));
        }
        writer.field("record_type", at..at + 2, kind)?;
        writer.field("record_length", at + 2..at + 4, length as u16)?;
        let address = match kind {
            1 => 4,
            2 => 16,
            _ => 0,
        };
        if address > 0 && length > address {
            let raw = writer.slice(value.start..value.start + address)?;
            let text = match raw.len() {
                4 => Ipv4Addr::from(<[u8; 4]>::try_from(raw).expect("4 bytes")).to_string(),
                _ => Ipv6Addr::from(<[u8; 16]>::try_from(raw).expect("16 bytes")).to_string(),
            };
            writer.field("address", value.start..value.start + address, text)?;
            // Then one or more names, each ended by a zero byte.
            let mut cursor = value.start + address;
            while cursor < value.end {
                let rest = writer.slice(cursor..value.end)?;
                let end = rest
                    .iter()
                    .position(|&byte| byte == 0)
                    .map_or(value.end, |nul| cursor + nul + 1);
                let name = String::from_utf8_lossy(writer.slice(cursor..end)?)
                    .trim_end_matches('\0')
                    .to_string();
                writer.field("name", cursor..end, name)?;
                cursor = end;
            }
        } else if !value.is_empty() {
            let raw = writer.slice(value.clone())?;
            writer.field("record_value", value.clone(), hex(raw))?;
        }
        if value.end < padded {
            writer.field("padding", value.end..padded, FieldValue::Unsigned(0))?;
        }
        at = padded;
        if kind == 0 {
            return Ok(at);
        }
    }
}

/// A decryption secrets block's secrets: their type, length and bytes, text
/// when the type is a key log; returns where the block's options begin.
fn secrets(writer: &mut UnitWriter<'_>, body_end: usize) -> Result<usize, NetError> {
    /// `TLSK`, an NSS key log; `WGKL`, a WireGuard key log.
    const KEY_LOGS: [u32; 2] = [0x544C_534B, 0x5747_4B4C];
    let kind = writer.u32(8)?;
    let length = writer.u32(12)? as usize;
    let data = 16..16 + length;
    let padded = 16 + length.div_ceil(4) * 4;
    if padded > body_end {
        return Err(NetError::Malformed(format!(
            "{length} bytes of secrets run past their block"
        )));
    }
    writer.field("secrets_type", 8..12, kind)?;
    writer.field("secrets_length", 12..16, length as u32)?;
    if !data.is_empty() {
        let raw = writer.slice(data.clone())?;
        let value = match std::str::from_utf8(raw) {
            Ok(text) if KEY_LOGS.contains(&kind) => text.to_string(),
            _ => hex(raw),
        };
        writer.field("secrets", data.clone(), value)?;
    }
    if data.end < padded {
        writer.field("padding", data.end..padded, FieldValue::Unsigned(0))?;
    }
    Ok(padded)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An option's value: text where the format says so, a number when it is one,
/// two, four or eight bytes, and hexadecimal otherwise.
fn option_value(
    writer: &UnitWriter<'_>,
    kind: PcapngBlockKind,
    code: u16,
    range: Range<usize>,
) -> Result<FieldValue, NetError> {
    let value = writer.slice(range.clone())?;
    if text_option(kind, code)
        && let Ok(text) = std::str::from_utf8(value)
    {
        return Ok(FieldValue::Text(text.trim_end_matches('\0').to_string()));
    }
    // ns_dnsIP4addr and ns_dnsIP6addr: the DNS server's address.
    match (kind, code, value.len()) {
        (PcapngBlockKind::NameResolution, 3, 4) => {
            let octets = <[u8; 4]>::try_from(value).expect("4 bytes");
            return Ok(FieldValue::Text(Ipv4Addr::from(octets).to_string()));
        }
        (PcapngBlockKind::NameResolution, 4, 16) => {
            let octets = <[u8; 16]>::try_from(value).expect("16 bytes");
            return Ok(FieldValue::Text(Ipv6Addr::from(octets).to_string()));
        }
        _ => {}
    }
    Ok(match value.len() {
        1 => FieldValue::Unsigned(value[0].into()),
        2 => FieldValue::Unsigned(writer.u16(range.start)?.into()),
        4 => FieldValue::Unsigned(writer.u32(range.start)?.into()),
        8 => FieldValue::Unsigned(writer.u64(range.start)?),
        _ => FieldValue::Text(hex(value)),
    })
}
