use super::message;
use crate::internet::bits;
use crate::wire::{bytes, each_message, number, or_bytes, packed, uint};
use crate::{Dissector, Handoff, NetError, PayloadReason, Transport, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId};

/// OpenVPN's packets, one per UDP datagram or each after a two-byte length
/// over TCP: an opcode and key id, then for the control channel the
/// session id, the acknowledgments with the peer's session id, and the
/// packet id, before the TLS bytes they carry in order. Those bytes are
/// kept as a payload naming TLS rather than read, since the reliability
/// layer splits records across packets. Data packets are an encrypted
/// payload, after a peer id for `P_DATA_V2`. Bytes after a hard reset's
/// header (early negotiation) stay bytes. Packets protected with
/// tls-auth or tls-crypt put an HMAC where the acknowledgments would be;
/// when the layout does not fit, the rest stays bytes.
pub struct OpenVpn;

impl Dissector for OpenVpn {
    fn protocol(&self) -> GrammarName {
        "openvpn".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let tcp = unit.transport() == Some(Transport::Tcp);
        each_message(unit, 0, |unit, at| packet(unit, at, tcp))
    }
}

fn packet(unit: &mut UnitWriter<'_>, at: usize, tcp: bool) -> Result<(NodeId, usize), NetError> {
    let mut children = Vec::new();
    let (start, end) = if tcp {
        let (field, length) = number(unit, "packet_length", at, 2)?;
        children.push(field);
        let end = at + 2 + length as usize;
        if length == 0 {
            return Err(NetError::Malformed("an empty OpenVPN packet".into()));
        }
        unit.slice(at..end)?;
        (at + 2, end)
    } else {
        (at, unit.len())
    };
    let byte = unit.u8(start)?;
    let opcode = byte >> 3;
    let name = opcode_name(opcode)
        .ok_or_else(|| NetError::Malformed(format!("OpenVPN opcode {opcode}")))?;
    let head = start..start + 1;
    let subfields = [
        unit.make_bit_field("opcode", head.clone(), bits(0, 5), opcode)?,
        unit.make_bit_field("key_id", head.clone(), bits(5, 3), byte & 7)?,
    ];
    children.push(packed(
        unit,
        "opcode_key_id",
        head,
        byte.into(),
        &subfields,
    )?);
    let body = start + 1..end;
    match opcode {
        6 => children.push(unit.make_payload(body, PayloadReason::Encrypted, None)?),
        9 => {
            children.push(unit.make_field(
                "peer_id",
                body.start..body.start + 3,
                uint(unit, body.start, 3)?,
            )?);
            children.push(unit.make_payload(
                body.start + 3..end,
                PayloadReason::Encrypted,
                None,
            )?);
        }
        _ => {
            let read = body.clone();
            children.extend(or_bytes(unit, "data", body, |unit| {
                control(unit, opcode, read)
            })?);
        }
    }
    Ok((
        message(unit, name, "code:openvpn", at..end, &children)?,
        end,
    ))
}

/// A control-channel packet's body.
fn control(
    unit: &mut UnitWriter<'_>,
    opcode: u8,
    body: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let mut at = body.start;
    let need = |at: usize, width: usize| {
        if at + width > body.end {
            Err(NetError::Malformed(
                "an OpenVPN control packet overruns".into(),
            ))
        } else {
            Ok(())
        }
    };
    need(at, 8)?;
    let mut nodes = vec![bytes(unit, "session_id", at..at + 8)?];
    at += 8;
    if opcode == 10 || opcode == 11 {
        // tls-crypt-v2: what follows is sealed.
        if at < body.end {
            nodes.push(unit.make_payload(at..body.end, PayloadReason::Encrypted, None)?);
        }
        return Ok(nodes);
    }
    need(at, 1)?;
    let (count_field, count) = number(unit, "ack_count", at, 1)?;
    nodes.push(count_field);
    at += 1;
    if count > 0 {
        let count = count as usize;
        need(at, 4 * count + 8)?;
        for _ in 0..count {
            nodes.push(number(unit, "ack_packet_id", at, 4)?.0);
            at += 4;
        }
        nodes.push(bytes(unit, "remote_session_id", at..at + 8)?);
        at += 8;
    }
    if opcode != 5 {
        need(at, 4)?;
        nodes.push(number(unit, "message_packet_id", at, 4)?.0);
        at += 4;
    }
    if at < body.end {
        if opcode != 4 {
            // Early negotiation TLVs on a hard reset.
            nodes.push(bytes(unit, "data", at..body.end)?);
            return Ok(nodes);
        }
        let tls = "tls".parse().expect("listed");
        nodes.push(unit.make_payload(at..body.end, PayloadReason::Undecoded, Some(&tls))?);
    }
    Ok(nodes)
}

/// The name of opcode `opcode`.
fn opcode_name(opcode: u8) -> Option<&'static str> {
    Some(match opcode {
        1 => "hard_reset_client_v1",
        2 => "hard_reset_server_v1",
        3 => "soft_reset_v1",
        4 => "control_v1",
        5 => "ack_v1",
        6 => "data_v1",
        7 => "hard_reset_client_v2",
        8 => "hard_reset_server_v2",
        9 => "data_v2",
        10 => "hard_reset_client_v3",
        11 => "control_wkc_v1",
        _ => return None,
    })
}
