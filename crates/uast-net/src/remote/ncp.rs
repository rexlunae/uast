use crate::address::hex;
use crate::internet::bits;
use crate::wire::{bytes, each_message, number, packed, text};
use crate::{Dissector, FieldValue, Handoff, NetError, Transport, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// NetWare Core Protocol, NetWare's file and print service, on IPX socket
/// 0x451 or, as NCP over IP, on TCP and UDP port 524.
///
/// Each packet is a message: its type, then a request's sequence number,
/// connection, task and function, or a reply's completion code and
/// connection status, then what the function carries, as bytes. Over TCP
/// each packet follows NCP over IP's header: a signature, a length, a
/// version and, for requests, the reply buffer's size.
pub struct Ncp;

impl Dissector for Ncp {
    fn protocol(&self) -> GrammarName {
        "ncp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        if unit.transport() == Some(Transport::Tcp) {
            return each_message(unit, 0, over_ip);
        }
        let len = unit.len();
        let children = packet(unit, 0..len)?;
        let node = message(unit, 0, 0..len, &children)?;
        unit.message(node);
        Ok(Handoff::none())
    }
}

/// One NCP-over-IP message, and where it ends.
fn over_ip(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let signature = unit.slice(at..at + 4)?;
    let request = match signature {
        b"DmdT" => true,
        b"tNcP" => false,
        _ => {
            return Err(NetError::Malformed(format!(
                "NCP over IP signature {}",
                hex(signature)
            )));
        }
    };
    let word = unit.u32(at + 4)?;
    let length = (word & 0x7FFF_FFFF) as usize;
    let header = if request { 16 } else { 12 };
    let end = at + length;
    if length < header + 2 || end > unit.len() {
        return Err(NetError::Truncated {
            offset: at,
            needed: length,
            available: unit.len() - at,
        });
    }
    let range = at + 4..at + 8;
    let subfields = [
        unit.make_bit_field("packet_signature", range.clone(), bits(0, 1), word >> 31)?,
        unit.make_bit_field("length", range.clone(), bits(1, 31), length as u64)?,
    ];
    let mut children = vec![
        text(unit, "signature", at..at + 4)?,
        packed(unit, "length", range, word.into(), &subfields)?,
        number(unit, "version", at + 8, 4)?.0,
    ];
    if request {
        children.push(number(unit, "reply_buffer_size", at + 12, 4)?.0);
    }
    children.extend(packet(unit, at + header..end)?);
    Ok((message(unit, at + header, at..end, &children)?, end))
}

/// A packet as a message, named for the type in its first two bytes, which
/// start at `packet`.
fn message(
    unit: &mut UnitWriter<'_>,
    packet: usize,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    let kind = match unit.u16(packet)? {
        0x1111 => "create_service_connection",
        0x2222 => "request",
        0x3333 => "reply",
        0x5555 => "destroy_service_connection",
        0x7777 => "burst",
        _ => "positive_acknowledgement",
    };
    unit.node(
        WireNode::Message,
        range,
        vec![
            ("name", FieldValue::Text(kind.into())),
            ("language", FieldValue::Text("code:ncp".into())),
        ],
        children,
    )
}

/// An NCP packet filling `range`.
fn packet(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let at = range.start;
    let kind = unit.u16(at)?;
    let mut nodes = vec![number(unit, "type", at, 2)?.0];
    let next = match kind {
        0x1111 | 0x2222 | 0x5555 => {
            for (name, offset) in [
                ("sequence_number", 2),
                ("connection_low", 3),
                ("task_number", 4),
                ("connection_high", 5),
            ] {
                nodes.push(number(unit, name, at + offset, 1)?.0);
            }
            if kind == 0x2222 {
                nodes.push(number(unit, "function", at + 6, 1)?.0);
                at + 7
            } else {
                at + 6
            }
        }
        0x3333 | 0x9999 => {
            for (name, offset) in [
                ("sequence_number", 2),
                ("connection_low", 3),
                ("task_number", 4),
                ("connection_high", 5),
                ("completion_code", 6),
                ("connection_status", 7),
            ] {
                nodes.push(number(unit, name, at + offset, 1)?.0);
            }
            at + 8
        }
        0x7777 => at + 2,
        _ => return Err(NetError::Malformed(format!("NCP packet type {kind:#06x}"))),
    };
    if next > range.end {
        return Err(NetError::Malformed("an NCP header overruns".into()));
    }
    if next < range.end {
        let name = match kind {
            0x3333 | 0x9999 => "reply_data",
            0x7777 => "burst",
            _ => "request_data",
        };
        nodes.push(bytes(unit, name, next..range.end)?);
    }
    Ok(nodes)
}
