use super::message;
use crate::address::hex;
use crate::internet::bits;
use crate::wire::{bytes, packed};
use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId};

/// DECnet Phase IV over Ethernet (obsolete): the routing layer's
/// little-endian length, any padding, and its flags, then a long or short
/// data header — destination and source as area and node, the visit count
/// and protocol type — carrying an NSP message, or a control message:
/// router and endnode hellos read field by field, other control messages
/// kept as bytes. An NSP message is its flags, destination and source
/// links, then its data segment or the rest as bytes. Integers are
/// little-endian, as DECnet writes them; a 6-byte Ethernet id is
/// `AA-00-04-00` and the node address.
pub struct Decnet;

impl Dissector for Decnet {
    fn protocol(&self) -> GrammarName {
        "decnet".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let length = usize::from(unit.u16(0)?);
        unit.field("length", 0..2, length as u64)?;
        let end = 2 + length;
        unit.slice(2..end)?;
        let mut at = 2;
        within(at..at + 1, end)?;
        let first = unit.u8(at)?;
        if first & 0x80 != 0 {
            let pad = usize::from(first & 0x7F);
            if pad == 0 || at + pad >= end {
                return Err(NetError::Malformed(format!(
                    "DECnet padding of {pad} bytes"
                )));
            }
            unit.field("padding", at..at + pad, first)?;
            at += pad;
        }
        let flags = unit.u8(at)?;
        if end < unit.len() {
            unit.trailer("ethernet_padding", end..unit.len(), 0u8)?;
        }
        if flags & 1 != 0 {
            unit.packed(
                "flags",
                at..at + 1,
                &[
                    ("reserved", bits(0, 4)),
                    ("type", bits(4, 3)),
                    ("control", bits(7, 1)),
                ],
            )?;
            let kind = (flags >> 1) & 7;
            let body = at + 1..end;
            let (name, children) = control(unit, kind, body)?;
            let msg = message(unit, name, "code:decnet", at..end, &children)?;
            unit.message(msg);
            return Ok(Handoff::none());
        }
        unit.packed(
            "flags",
            at..at + 1,
            &[
                ("padding", bits(0, 1)),
                ("version", bits(1, 1)),
                ("intra_ethernet", bits(2, 1)),
                ("return_to_sender", bits(3, 1)),
                ("return_requested", bits(4, 1)),
                ("format", bits(5, 2)),
                ("control", bits(7, 1)),
            ],
        )?;
        at += 1;
        match flags & 0x07 {
            6 => {
                within(at..at + 20, end)?;
                unit.field("destination_area", at..at + 1, unit.u8(at)?)?;
                unit.field("destination_subarea", at + 1..at + 2, unit.u8(at + 1)?)?;
                id(unit, "destination", at + 2)?;
                unit.field("source_area", at + 8..at + 9, unit.u8(at + 8)?)?;
                unit.field("source_subarea", at + 9..at + 10, unit.u8(at + 9)?)?;
                id(unit, "source", at + 10)?;
                unit.field("next_level_2_router", at + 16..at + 17, unit.u8(at + 16)?)?;
                unit.field("visit_count", at + 17..at + 18, unit.u8(at + 17)?)?;
                unit.field("service_class", at + 18..at + 19, unit.u8(at + 18)?)?;
                unit.field("protocol_type", at + 19..at + 20, unit.u8(at + 19)?)?;
                at += 20;
            }
            2 => {
                within(at..at + 5, end)?;
                let destination = unit.u16(at)?;
                unit.field("destination", at..at + 2, node(destination))?;
                let source = unit.u16(at + 2)?;
                unit.field("source", at + 2..at + 4, node(source))?;
                unit.field("forward", at + 4..at + 5, unit.u8(at + 4)?)?;
                at += 5;
            }
            other => {
                return Err(NetError::Malformed(format!("DECnet data format {other}")));
            }
        }
        let msg = nsp(unit, at..end)?;
        unit.message(msg);
        Ok(Handoff::none())
    }
}

/// Whether `range` ends by `end`, where the routing layer's length says
/// DECnet's bytes stop; what follows is Ethernet's padding.
fn within(range: Range<usize>, end: usize) -> Result<(), NetError> {
    if range.end > end {
        return Err(NetError::Malformed(format!(
            "a DECnet field at {}..{} past its length's end at {end}",
            range.start, range.end
        )));
    }
    Ok(())
}

/// A node address as `area.node`.
fn node(address: u16) -> String {
    format!("{}.{}", address >> 10, address & 0x03FF)
}

/// A 6-byte Ethernet id at `at`, in the header.
fn id(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<(), NetError> {
    let node = make_id(unit, name, at)?;
    unit.header.push(node);
    Ok(())
}

/// A 6-byte Ethernet id at `at`: the HIORD prefix `AA-00-04-00` and a
/// node address, or bytes when the prefix is another.
fn make_id(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<NodeId, NetError> {
    let prefix = unit.slice(at..at + 4)?;
    let value = if prefix == [0xAA, 0x00, 0x04, 0x00] {
        node(unit.u16(at + 4)?)
    } else {
        hex(unit.slice(at..at + 6)?)
    };
    unit.make_field(name, at..at + 6, value)
}

/// A control message of type `kind` filling `body`: its name and fields.
fn control(
    unit: &mut UnitWriter<'_>,
    kind: u8,
    body: Range<usize>,
) -> Result<(&'static str, Vec<NodeId>), NetError> {
    let at = body.start;
    let name = match kind {
        0 => "initialization",
        1 => "verification",
        2 => "hello_and_test",
        3 => "level_1_routing",
        4 => "level_2_routing",
        5 => "router_hello",
        6 => "endnode_hello",
        _ => "control",
    };
    let mut nodes = Vec::new();
    let mut next = at;
    if kind == 5 || kind == 6 {
        within(at..at + 12, body.end)?;
        nodes.push(bytes(unit, "version", at..at + 3)?);
        nodes.push(make_id(unit, "id", at + 3)?);
        nodes.push(unit.make_field("information", at + 9..at + 10, unit.u8(at + 9)?)?);
        nodes.push(unit.make_field("block_size", at + 10..at + 12, unit.u16(at + 10)?)?);
        next = at + 12;
        if kind == 5 {
            within(next..next + 6, body.end)?;
            nodes.push(unit.make_field("priority", next..next + 1, unit.u8(next)?)?);
            nodes.push(unit.make_field("area", next + 1..next + 2, unit.u8(next + 1)?)?);
            nodes.push(unit.make_field("hello_timer", next + 2..next + 4, unit.u16(next + 2)?)?);
            nodes.push(unit.make_field("reserved", next + 4..next + 5, unit.u8(next + 4)?)?);
            let size = usize::from(unit.u8(next + 5)?);
            nodes.push(unit.make_field("router_list_length", next + 5..next + 6, size as u64)?);
            next += 6;
            if size > 0 && next + size <= body.end {
                nodes.push(bytes(unit, "router_list", next..next + size)?);
                next += size;
            }
        } else {
            within(next..next + 19, body.end)?;
            nodes.push(unit.make_field("area", next..next + 1, unit.u8(next)?)?);
            nodes.push(bytes(unit, "verification_seed", next + 1..next + 9)?);
            nodes.push(make_id(unit, "neighbor", next + 9)?);
            nodes.push(unit.make_field(
                "hello_timer",
                next + 15..next + 17,
                unit.u16(next + 15)?,
            )?);
            nodes.push(unit.make_field("reserved", next + 17..next + 18, unit.u8(next + 17)?)?);
            let size = usize::from(unit.u8(next + 18)?);
            nodes.push(unit.make_field("data_length", next + 18..next + 19, size as u64)?);
            next += 19;
            if size > 0 && next + size <= body.end {
                nodes.push(bytes(unit, "test_data", next..next + size)?);
                next += size;
            }
        }
    }
    if next < body.end {
        nodes.push(bytes(unit, "data", next..body.end)?);
    }
    Ok((name, nodes))
}

/// The NSP message filling `range`.
fn nsp(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<NodeId, NetError> {
    let at = range.start;
    within(at..at + 3, range.end)?;
    let flags = unit.u8(at)?;
    let name = match flags {
        0x08 => "connect_initiate",
        0x18 => "retransmitted_connect_initiate",
        0x28 => "connect_confirm",
        0x38 => "disconnect_initiate",
        0x48 => "disconnect_confirm",
        0x04 => "data_acknowledgment",
        0x14 => "other_data_acknowledgment",
        0x24 => "connect_acknowledgment",
        0x10 => "link_service",
        0x30 => "interrupt",
        0x00 | 0x20 | 0x40 | 0x60 => "data_segment",
        _ => "nsp",
    };
    let head = at..at + 1;
    let subfields = [
        unit.make_bit_field("subtype", head.clone(), bits(1, 3), (flags >> 4) & 7)?,
        unit.make_bit_field("type", head.clone(), bits(4, 2), (flags >> 2) & 3)?,
    ];
    let mut children = vec![packed(
        unit,
        "message_flags",
        head,
        flags.into(),
        &subfields,
    )?];
    children.push(unit.make_field("destination_link", at + 1..at + 3, unit.u16(at + 1)?)?);
    let mut next = at + 3;
    if flags != 0x24 {
        within(next..next + 2, range.end)?;
        children.push(unit.make_field("source_link", next..next + 2, unit.u16(next)?)?);
        next += 2;
    }
    if flags & 0x9F == 0 && next + 2 <= range.end {
        // A data segment: its acknowledgment number may come first, marked
        // by its top bit; the segment number always does.
        let mut word = unit.u16(next)?;
        if word & 0x8000 != 0 {
            within(next + 2..next + 4, range.end)?;
            children.push(unit.make_field("acknowledgment_number", next..next + 2, word)?);
            next += 2;
            word = unit.u16(next)?;
        }
        children.push(unit.make_field("segment_number", next..next + 2, word)?);
        next += 2;
        if next < range.end {
            children.push(unit.make_payload(next..range.end, PayloadReason::Data, None)?);
        }
        next = range.end;
    }
    if next < range.end {
        children.push(bytes(unit, "data", next..range.end)?);
    }
    message(unit, name, "code:decnet", range, &children)
}
