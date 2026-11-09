use super::codes::varint;
use crate::internet::bits;
use crate::wire::{bytes, number, packed};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::{GrammarName, NodeId, WireNode};

/// QUIC version 1 (RFC 9000) and 2 (RFC 9369), its invariants (RFC 8999)
/// and the parts of its headers that are not protected.
///
/// Each packet in a datagram is a message. A long header gives its form
/// and fixed bits and packet type, the version, and the destination and
/// source connection ids; then an Initial packet's token, and an Initial,
/// 0-RTT or Handshake packet's length, after which its packet number and
/// payload are protected. A Retry packet holds its token and integrity tag,
/// and a Version Negotiation packet the versions the server supports. A
/// short header's connection id has the length the handshake chose, so
/// everything after its first byte is kept as protected. Packets with
/// lengths are coalesced in one datagram.
pub struct Quic;

/// QUIC version 2's number (RFC 9369).
const VERSION_2: u32 = 0x6B33_43CF;

impl Dissector for Quic {
    fn protocol(&self) -> GrammarName {
        "quic".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut at = 0;
        while at < unit.len() {
            let mark = unit.mark();
            match packet(unit, at) {
                Ok((node, end)) => {
                    unit.message(node);
                    at = end;
                }
                Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
                Err(refusal) if at == 0 => return Err(refusal),
                // Bytes after a packet that are no packet: padding, or junk.
                Err(_) => {
                    unit.rollback(mark);
                    return Ok(Handoff::opaque(at..unit.len(), PayloadReason::Malformed));
                }
            }
        }
        Ok(Handoff::none())
    }
}

fn packet(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let first = unit.u8(at)?;
    let len = unit.len();
    let byte = at..at + 1;
    if first & 0x80 == 0 {
        if first & 0x40 == 0 {
            return Err(NetError::Malformed(
                "a QUIC short header clears its fixed bit".into(),
            ));
        }
        let subfields = [
            unit.make_bit_field("header_form", byte.clone(), bits(0, 1), 0u8)?,
            unit.make_bit_field("fixed_bit", byte.clone(), bits(1, 1), 1u8)?,
            unit.make_bit_field("spin_bit", byte.clone(), bits(2, 1), (first >> 5) & 1)?,
        ];
        let mut children = vec![packed(unit, "header", byte, first.into(), &subfields)?];
        if at + 1 < len {
            children.push(unit.make_payload(at + 1..len, PayloadReason::Encrypted, None)?);
        }
        return Ok((
            message(unit, "short_header", None, at..len, &children)?,
            len,
        ));
    }
    let version = unit.u32(at + 1)?;
    let raw = (first >> 4) & 0x03;
    // Version 2 numbers its packet types differently.
    let kind = if version == 0 {
        "version_negotiation"
    } else {
        let index = if version == VERSION_2 {
            (raw + 3) % 4
        } else {
            raw
        };
        ["initial", "0rtt", "handshake", "retry"][usize::from(index)]
    };
    if version != 0 && first & 0x40 == 0 {
        return Err(NetError::Malformed(
            "a QUIC long header clears its fixed bit".into(),
        ));
    }
    let subfields = [
        unit.make_bit_field("header_form", byte.clone(), bits(0, 1), 1u8)?,
        unit.make_bit_field("fixed_bit", byte.clone(), bits(1, 1), (first >> 6) & 1)?,
        unit.make_bit_field("long_packet_type", byte.clone(), bits(2, 2), raw)?,
        unit.make_bit_field("type_specific_bits", byte.clone(), bits(4, 4), first & 0x0F)?,
    ];
    let mut children = vec![
        packed(unit, "header", byte, first.into(), &subfields)?,
        unit.make_field("version", at + 1..at + 5, version)?,
    ];
    let mut cursor = at + 5;
    for name in ["destination_connection_id", "source_connection_id"] {
        let (field, length) = number(unit, &format!("{name}_length"), cursor, 1)?;
        children.push(field);
        cursor += 1;
        let end = cursor + length as usize;
        if version != 0 && length > 20 {
            return Err(NetError::Malformed(format!(
                "a {length}-byte QUIC connection id"
            )));
        }
        if length > 0 {
            children.push(bytes(unit, name, cursor..end)?);
        }
        cursor = end;
    }
    let end = match kind {
        "version_negotiation" => {
            if !(len - cursor).is_multiple_of(4) || cursor == len {
                return Err(NetError::Malformed(
                    "a Version Negotiation packet's versions".into(),
                ));
            }
            while cursor < len {
                children.push(unit.make_field(
                    "supported_version",
                    cursor..cursor + 4,
                    unit.u32(cursor)?,
                )?);
                cursor += 4;
            }
            len
        }
        "retry" => {
            if len < cursor + 16 {
                return Err(NetError::Truncated {
                    offset: cursor,
                    needed: 16,
                    available: len - cursor,
                });
            }
            if cursor < len - 16 {
                children.push(bytes(unit, "retry_token", cursor..len - 16)?);
            }
            children.push(bytes(unit, "retry_integrity_tag", len - 16..len)?);
            len
        }
        _ => {
            if kind == "initial" {
                let (length, next) = varint(unit, cursor, len)?;
                children.push(unit.make_field("token_length", cursor..next, length)?);
                cursor = next;
                if length > 0 {
                    let token = cursor + length as usize;
                    children.push(bytes(unit, "token", cursor..token)?);
                    cursor = token;
                }
            }
            let (length, next) = varint(unit, cursor, len)?;
            children.push(unit.make_field("length", cursor..next, length)?);
            cursor = next;
            let end = cursor + length as usize;
            if end > len {
                return Err(NetError::Truncated {
                    offset: cursor,
                    needed: length as usize,
                    available: len - cursor,
                });
            }
            if cursor < end {
                children.push(unit.make_payload(cursor..end, PayloadReason::Encrypted, None)?);
            }
            end
        }
    };
    let release = match version {
        1 => Some("1"),
        VERSION_2 => Some("2"),
        _ => None,
    };
    Ok((message(unit, kind, release, at..end, &children)?, end))
}

fn message(
    unit: &mut UnitWriter<'_>,
    name: &str,
    version: Option<&str>,
    range: std::ops::Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    let mut facts = vec![("name", FieldValue::Text(name.into()))];
    if let Some(version) = version {
        facts.push(("language", FieldValue::Text(format!("code:quic@{version}"))));
    }
    unit.node(WireNode::Message, range, facts, children)
}
