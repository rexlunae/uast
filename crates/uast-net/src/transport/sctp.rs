use crate::address::hex;
use crate::{
    Demux, Dissector, Handoff, NetError, PayloadReason, PortNumber, Transport, UnitWriter,
};
use std::ops::Range;
use uast_core::{ByteOrder, GrammarName, NodeId};

/// SCTP (RFC 9260): a common header — ports, a verification tag and a
/// CRC-32c checksum — then chunks, each a type, flags and a length, padded
/// to four bytes.
///
/// The header is big-endian, and the checksum is not: RFC 9260 appendix A
/// writes the CRC's least significant byte first, so the field says it is
/// little-endian and its value is the CRC. Its verdict is `checksum_valid`,
/// given when the packet is whole.
/// Chunks are options; when the last is a DATA chunk holding a whole user
/// message, the message is the payload, read as the protocol its ports name.
pub struct Sctp;

const DATA: u8 = 0;

impl Dissector for Sctp {
    fn protocol(&self) -> GrammarName {
        "sctp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let source = PortNumber(unit.u16(0)?);
        let destination = PortNumber(unit.u16(2)?);
        unit.field("source_port", 0..2, source.0)?;
        unit.field("destination_port", 2..4, destination.0)?;
        unit.field("verification_tag", 4..8, unit.u32(4)?)?;
        let checksum = unit.u32_in(8, ByteOrder::Little)?;
        unit.field_in("checksum", 8..12, checksum, ByteOrder::Little)?;
        // The CRC covers the whole packet, so a capture that cut it gets no
        // verdict. Read alone, the bytes given are taken as the packet.
        if unit.endpoints().is_none_or(|at| at.length == unit.len()) {
            unit.attribute("checksum_valid", crc32c(unit.bytes()) == checksum);
        }

        let mut at = 12;
        while at < unit.len() {
            let kind = unit.u8(at)?;
            let flags = unit.u8(at + 1)?;
            let length = usize::from(unit.u16(at + 2)?);
            if length < 4 {
                return Err(NetError::Malformed(format!(
                    "SCTP chunk {kind} at {at} has length {length}"
                )));
            }
            let end = at + length;
            let padded = (at + length.div_ceil(4) * 4).min(unit.len());
            unit.slice(at..end)?;
            let last = padded >= unit.len();
            let mut fields = vec![
                unit.make_field("type", at..at + 1, kind)?,
                unit.make_field("flags", at + 1..at + 2, flags)?,
                unit.make_field("length", at + 2..at + 4, length as u64)?,
            ];
            // A whole message (beginning and ending flags) in the last chunk.
            if kind == DATA && last && flags & 3 == 3 && length > 16 {
                fields.extend(data_header(unit, at)?);
                unit.option(kind, at..at + 16, &fields)?;
                if padded > end {
                    unit.trailer("padding", end..padded, 0u8)?;
                }
                return Ok(Handoff::to(
                    at + 16..end,
                    Demux::Ports {
                        transport: Transport::Sctp,
                        source,
                        destination,
                    },
                ));
            }
            fields.extend(chunk_body(unit, kind, at + 4..end)?);
            if padded > end {
                fields.push(unit.make_field("padding", end..padded, 0u8)?);
            }
            unit.option(kind, at..padded, &fields)?;
            at = padded;
        }
        Ok(Handoff::opaque(0..0, PayloadReason::Data))
    }
}

/// A DATA chunk's fields after its type, flags and length.
fn data_header(unit: &mut UnitWriter<'_>, at: usize) -> Result<Vec<NodeId>, NetError> {
    Ok(vec![
        unit.make_field("tsn", at + 4..at + 8, unit.u32(at + 4)?)?,
        unit.make_field("stream_id", at + 8..at + 10, unit.u16(at + 8)?)?,
        unit.make_field("stream_sequence", at + 10..at + 12, unit.u16(at + 10)?)?,
        unit.make_field("payload_protocol", at + 12..at + 16, unit.u32(at + 12)?)?,
    ])
}

/// A chunk's fields after its type, flags and length, by type.
fn chunk_body(
    unit: &mut UnitWriter<'_>,
    kind: u8,
    body: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let at = body.start;
    let mut fields = Vec::new();
    match kind {
        DATA if body.len() >= 12 => {
            fields.extend(data_header(unit, at - 4)?);
            if body.len() > 12 {
                let data = at + 12..body.end;
                fields.push(unit.make_field("user_data", data.clone(), hex(unit.slice(data)?))?);
            }
            return Ok(fields);
        }
        // INIT and INIT ACK.
        1 | 2 if body.len() >= 16 => {
            fields.push(unit.make_field("initiate_tag", at..at + 4, unit.u32(at)?)?);
            fields.push(unit.make_field("a_rwnd", at + 4..at + 8, unit.u32(at + 4)?)?);
            fields.push(unit.make_field("outbound_streams", at + 8..at + 10, unit.u16(at + 8)?)?);
            fields.push(unit.make_field(
                "inbound_streams",
                at + 10..at + 12,
                unit.u16(at + 10)?,
            )?);
            fields.push(unit.make_field("initial_tsn", at + 12..at + 16, unit.u32(at + 12)?)?);
            fields.extend(parameters(unit, at + 16..body.end)?);
            return Ok(fields);
        }
        // SACK: gap blocks of two 16-bit offsets, then duplicate TSNs.
        3 if body.len() >= 12 => {
            fields.push(unit.make_field("cumulative_tsn_ack", at..at + 4, unit.u32(at)?)?);
            fields.push(unit.make_field("a_rwnd", at + 4..at + 8, unit.u32(at + 4)?)?);
            let gaps = usize::from(unit.u16(at + 8)?);
            let duplicates = usize::from(unit.u16(at + 10)?);
            fields.push(unit.make_field("gap_blocks", at + 8..at + 10, gaps as u64)?);
            fields.push(unit.make_field("duplicate_tsns", at + 10..at + 12, duplicates as u64)?);
            let mut cursor = at + 12;
            for _ in 0..gaps {
                fields.push(unit.make_field("gap_start", cursor..cursor + 2, unit.u16(cursor)?)?);
                fields.push(unit.make_field(
                    "gap_end",
                    cursor + 2..cursor + 4,
                    unit.u16(cursor + 2)?,
                )?);
                cursor += 4;
            }
            for _ in 0..duplicates {
                fields.push(unit.make_field(
                    "duplicate_tsn",
                    cursor..cursor + 4,
                    unit.u32(cursor)?,
                )?);
                cursor += 4;
            }
            if cursor != body.end {
                return Err(NetError::Malformed(format!(
                    "SACK lists {} bytes in a {}-byte body",
                    cursor - at,
                    body.len()
                )));
            }
            return Ok(fields);
        }
        _ => {}
    }
    if !body.is_empty() {
        fields.push(unit.make_field("value", body.clone(), hex(unit.slice(body)?))?);
    }
    Ok(fields)
}

/// INIT parameters: a type, a length counting both, a value, padded to four.
fn parameters(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let kind = unit.u16(at)?;
        let length = usize::from(unit.u16(at + 2)?);
        if length < 4 || at + length > range.end {
            return Err(NetError::Malformed(format!(
                "SCTP parameter {kind} at {at} has length {length}"
            )));
        }
        let end = at + length;
        let padded = (at + length.div_ceil(4) * 4).min(range.end);
        let mut fields = vec![
            unit.make_field("type", at..at + 2, kind)?,
            unit.make_field("length", at + 2..at + 4, length as u64)?,
        ];
        if length > 4 {
            fields.push(unit.make_field("value", at + 4..end, hex(unit.slice(at + 4..end)?))?);
        }
        if padded > end {
            fields.push(unit.make_field("padding", end..padded, 0u8)?);
        }
        nodes.push(unit.make_option(kind, at..padded, &fields)?);
        at = padded;
    }
    Ok(nodes)
}

/// CRC-32c (Castagnoli) over a packet with its checksum field taken as zero.
fn crc32c(packet: &[u8]) -> u32 {
    let mut crc = !0u32;
    for (index, &byte) in packet.iter().enumerate() {
        let byte = if (8..12).contains(&index) { 0 } else { byte };
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0x82F6_3B78
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
