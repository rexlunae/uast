use super::dce_reader::{Reader, hex};
use crate::internet::bits;
use crate::wire::{bytes, each_message, group};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, Transport, UnitWriter};
use std::ops::Range;
use uast_core::{ByteOrder, GrammarName, NodeId, WireNode};

/// DCE/RPC (The Open Group, C706), connection-oriented over TCP and
/// connectionless over UDP.
///
/// Each PDU states its data representation, whose first byte says whether
/// its integers are big- or little-endian, and is read in that order; the
/// unit declares the order of its first PDU. A connection-oriented PDU is
/// a message: its version, type, flags, representation, lengths and call
/// id; then a request's allocation hint, context and operation number, a
/// response's or fault's context and status, a bind's or alter context's
/// fragment sizes and presentation contexts, each an abstract syntax and
/// transfer syntaxes, or a bind acknowledgment's secondary address and
/// results; the stub data the interface defines, kept as data; and the
/// authentication verifier. UUIDs are written as their text form, the
/// first three fields read in the PDU's order. A connectionless PDU is its
/// eighty-byte header and its body.
pub struct DceRpc;

impl Dissector for DceRpc {
    fn protocol(&self) -> GrammarName {
        "dce-rpc".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let version = unit.u8(0)?;
        // Both kinds of PDU put the data representation at byte 4.
        let order = order_of(unit.u8(4)?);
        unit.declare_byte_order(order);
        if version == 4 && unit.transport() != Some(Transport::Tcp) {
            return connectionless(unit);
        }
        each_message(unit, 0, pdu)
    }
}

/// The byte order the first byte of a data representation names.
fn order_of(byte: u8) -> ByteOrder {
    if byte >> 4 == 1 {
        ByteOrder::Little
    } else {
        ByteOrder::Big
    }
}

/// One connection-oriented PDU, and where it ends.
fn pdu(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let version = unit.u8(at)?;
    if version != 5 {
        return Err(NetError::Malformed(format!("DCE/RPC version {version}")));
    }
    let order = order_of(unit.u8(at + 4)?);
    let reader = Reader::new(order);
    let kind = unit.u8(at + 2)?;
    let flags = unit.u8(at + 3)?;
    let length = reader.int(unit, at + 8, 2)? as usize;
    let auth_length = reader.int(unit, at + 10, 2)? as usize;
    if length < 16 {
        return Err(NetError::Malformed(format!(
            "a DCE/RPC PDU of {length} bytes"
        )));
    }
    let byte = at + 3..at + 4;
    let names = [
        "first_frag",
        "last_frag",
        "pending_cancel",
        "reserved",
        "conc_mpx",
        "did_not_execute",
        "maybe",
        "object_uuid",
    ];
    let mut flag_fields = Vec::new();
    for (index, name) in names.iter().enumerate() {
        flag_fields.push(unit.make_bit_field(
            name,
            byte.clone(),
            bits(7 - index as u32, 1),
            flags >> index & 1,
        )?);
    }
    let mut children = vec![
        unit.make_field("rpc_vers", at..at + 1, version)?,
        unit.make_field("rpc_vers_minor", at + 1..at + 2, unit.u8(at + 1)?)?,
        unit.make_field("ptype", at + 2..at + 3, kind)?,
        crate::wire::packed(unit, "pfc_flags", byte, flags.into(), &flag_fields)?,
        bytes(unit, "packed_drep", at + 4..at + 8)?,
        reader.field(unit, "frag_length", at + 8, 2)?.0,
        reader.field(unit, "auth_length", at + 10, 2)?.0,
        reader.field(unit, "call_id", at + 12, 4)?.0,
    ];
    let name = match kind {
        0 => "request",
        2 => "response",
        3 => "fault",
        11 => "bind",
        12 => "bind_ack",
        13 => "bind_nak",
        14 => "alter_context",
        15 => "alter_context_resp",
        16 => "auth3",
        17 => "shutdown",
        18 => "co_cancel",
        19 => "orphaned",
        _ => "pdu",
    };
    let end = at + length;
    if end > unit.len() {
        children.push(unit.make_payload(at + 16..unit.len(), PayloadReason::Fragment, None)?);
        let len = unit.len();
        return Ok((message(unit, name, order, at..len, &children)?, len));
    }
    // The verifier ends the PDU, after eight bytes saying how it is padded.
    let mut body_end = end;
    let mut verifier = Vec::new();
    if auth_length > 0 {
        let trailer = end
            .checked_sub(auth_length + 8)
            .filter(|&trailer| trailer >= at + 16)
            .ok_or_else(|| NetError::Malformed("a DCE/RPC verifier overruns".into()))?;
        let pad = usize::from(unit.u8(trailer + 2)?);
        body_end = trailer
            .checked_sub(pad)
            .filter(|&stop| stop >= at + 16)
            .ok_or_else(|| NetError::Malformed("DCE/RPC verifier padding".into()))?;
        if pad > 0 {
            verifier.push(bytes(unit, "auth_pad", body_end..trailer)?);
        }
        let fields = [
            reader.field(unit, "auth_type", trailer, 1)?.0,
            reader.field(unit, "auth_level", trailer + 1, 1)?.0,
            reader.field(unit, "auth_pad_length", trailer + 2, 1)?.0,
            reader.field(unit, "auth_reserved", trailer + 3, 1)?.0,
            reader.field(unit, "auth_context_id", trailer + 4, 4)?.0,
            bytes(unit, "auth_value", trailer + 8..end)?,
        ];
        verifier.push(group(unit, "sec_trailer", trailer..end, &fields)?);
    }
    let body = at + 16..body_end;
    children.extend(crate::wire::or_bytes(unit, "body", body.clone(), |unit| {
        body_of(unit, &reader, kind, flags, body)
    })?);
    children.extend(verifier);
    Ok((message(unit, name, order, at..end, &children)?, end))
}

/// A PDU's message, saying its byte order when it differs from the unit's,
/// which the first PDU declared.
fn message(
    unit: &mut UnitWriter<'_>,
    name: &str,
    order: ByteOrder,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    let mut facts = vec![
        ("name", FieldValue::Text(name.into())),
        ("language", FieldValue::Text("code:dce-rpc".into())),
    ];
    if order != unit.byte_order() {
        facts.push(("byte_order", FieldValue::Text(order.name().into())));
    }
    unit.node(WireNode::Message, range, facts, children)
}

/// What a PDU of type `kind` holds before its verifier.
fn body_of(
    unit: &mut UnitWriter<'_>,
    reader: &Reader,
    kind: u8,
    flags: u8,
    body: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let at = body.start;
    let mut nodes = Vec::new();
    let mut next = at;
    match kind {
        0 => {
            nodes.push(reader.field(unit, "alloc_hint", at, 4)?.0);
            nodes.push(reader.field(unit, "p_cont_id", at + 4, 2)?.0);
            nodes.push(reader.field(unit, "opnum", at + 6, 2)?.0);
            next = at + 8;
            if flags & 0x80 != 0 {
                nodes.push(reader.uuid(unit, "object", next)?);
                next += 16;
            }
        }
        2 | 3 => {
            nodes.push(reader.field(unit, "alloc_hint", at, 4)?.0);
            nodes.push(reader.field(unit, "p_cont_id", at + 4, 2)?.0);
            nodes.push(reader.field(unit, "cancel_count", at + 6, 1)?.0);
            nodes.push(reader.field(unit, "reserved", at + 7, 1)?.0);
            next = at + 8;
            if kind == 3 {
                nodes.push(reader.field(unit, "status", next, 4)?.0);
                nodes.push(reader.field(unit, "reserved2", next + 4, 4)?.0);
                next += 8;
            }
        }
        11 | 14 => {
            nodes.push(reader.field(unit, "max_xmit_frag", at, 2)?.0);
            nodes.push(reader.field(unit, "max_recv_frag", at + 2, 2)?.0);
            nodes.push(reader.field(unit, "assoc_group_id", at + 4, 4)?.0);
            let (field, count) = reader.field(unit, "n_context_elem", at + 8, 1)?;
            nodes.push(field);
            nodes.push(bytes(unit, "reserved", at + 9..at + 12)?);
            next = at + 12;
            for _ in 0..count {
                let start = next;
                let mut children = vec![reader.field(unit, "p_cont_id", next, 2)?.0];
                let (field, syntaxes) = reader.field(unit, "n_transfer_syn", next + 2, 1)?;
                children.push(field);
                children.push(reader.field(unit, "reserved", next + 3, 1)?.0);
                children.push(reader.syntax(unit, "abstract_syntax", next + 4)?);
                next += 24;
                for _ in 0..syntaxes {
                    children.push(reader.syntax(unit, "transfer_syntax", next)?);
                    next += 20;
                }
                nodes.push(group(unit, "p_cont_elem", start..next, &children)?);
            }
        }
        12 | 15 => {
            nodes.push(reader.field(unit, "max_xmit_frag", at, 2)?.0);
            nodes.push(reader.field(unit, "max_recv_frag", at + 2, 2)?.0);
            nodes.push(reader.field(unit, "assoc_group_id", at + 4, 4)?.0);
            let (field, size) = reader.field(unit, "sec_addr_length", at + 8, 2)?;
            nodes.push(field);
            next = at + 10;
            let size = size as usize;
            if size > 0 {
                let text = unit.slice(next..next + size)?;
                let text =
                    String::from_utf8_lossy(text.strip_suffix(&[0]).unwrap_or(text)).into_owned();
                nodes.push(unit.make_field("sec_addr", next..next + size, text)?);
                next += size;
            }
            // Aligned to four bytes from the PDU's start.
            let aligned = at - 16 + (next - (at - 16)).next_multiple_of(4);
            if aligned > next {
                nodes.push(bytes(unit, "pad", next..aligned)?);
                next = aligned;
            }
            let (field, count) = reader.field(unit, "n_results", next, 1)?;
            nodes.push(field);
            nodes.push(bytes(unit, "reserved", next + 1..next + 4)?);
            next += 4;
            for _ in 0..count {
                let children = [
                    reader.field(unit, "result", next, 2)?.0,
                    reader.field(unit, "reason", next + 2, 2)?.0,
                    reader.syntax(unit, "transfer_syntax", next + 4)?,
                ];
                nodes.push(group(unit, "p_result", next..next + 24, &children)?);
                next += 24;
            }
        }
        _ => {}
    }
    if next > body.end {
        return Err(NetError::Malformed("a DCE/RPC PDU's body overruns".into()));
    }
    if next < body.end {
        // A request's or response's stub data is what the interface defines.
        nodes.push(if matches!(kind, 0 | 2) {
            unit.make_payload(next..body.end, PayloadReason::Data, None)?
        } else {
            bytes(unit, "body", next..body.end)?
        });
    }
    Ok(nodes)
}

/// A connectionless PDU: its header and body.
fn connectionless(unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
    let reader = Reader::new(unit.byte_order());
    for (name, at) in [("rpc_vers", 0), ("ptype", 1), ("flags1", 2), ("flags2", 3)] {
        unit.field(name, at..at + 1, unit.u8(at)?)?;
    }
    unit.field("drep", 4..7, hex(unit.slice(4..7)?))?;
    unit.field("serial_hi", 7..8, unit.u8(7)?)?;
    for (name, at) in [("object", 8), ("if_id", 24), ("act_id", 40)] {
        let node = reader.uuid(unit, name, at)?;
        unit.header.push(node);
    }
    for (name, at, width) in [
        ("server_boot", 56, 4),
        ("if_vers", 60, 4),
        ("seqnum", 64, 4),
        ("opnum", 68, 2),
        ("ihint", 70, 2),
        ("ahint", 72, 2),
        ("len", 74, 2),
        ("fragnum", 76, 2),
    ] {
        let value = reader.int(unit, at, width)?;
        unit.field(name, at..at + width, value)?;
    }
    unit.field("auth_proto", 78..79, unit.u8(78)?)?;
    unit.field("serial_lo", 79..80, unit.u8(79)?)?;
    let length = reader.int(unit, 74, 2)? as usize;
    let end = (80 + length).min(unit.len());
    if end < unit.len() {
        let rest = end..unit.len();
        unit.trailer("authentication", rest.clone(), hex(unit.slice(rest)?))?;
    }
    Ok(Handoff::opaque(80..end, PayloadReason::Data))
}
