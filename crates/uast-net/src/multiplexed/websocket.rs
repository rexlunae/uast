use crate::address::hex;
use crate::internet::bits;
use crate::wire::{bytes, each_message, packed, uint};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::{GrammarName, NodeId, WireNode};

/// WebSocket frames (RFC 6455 §5), which follow an HTTP/1.1 upgrade.
///
/// Every frame is a message: its FIN flag, reserved bits and opcode, its
/// mask flag and length (in seven bits, or 16 or 64 more), the masking key,
/// and the payload, unmasked — text for a text frame, a status code and
/// reason for a close, bytes otherwise. A payload a negotiated extension
/// compressed (its first reserved bit set) stays data. A frame the bytes
/// end inside keeps its rest as a fragment.
pub struct WebSocket;

impl Dissector for WebSocket {
    fn protocol(&self) -> GrammarName {
        "websocket".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        each_message(unit, 0, frame)
    }
}

fn frame(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let first = unit.u8(at)?;
    let second = unit.u8(at + 1)?;
    let opcode = first & 0x0F;
    if matches!(opcode, 3..=7 | 11..=15) {
        return Err(NetError::Malformed(format!(
            "WebSocket opcode {opcode} is reserved"
        )));
    }
    let range = at..at + 1;
    let head = [
        unit.make_bit_field("fin", range.clone(), bits(0, 1), first >> 7)?,
        unit.make_bit_field("rsv1", range.clone(), bits(1, 1), (first >> 6) & 1)?,
        unit.make_bit_field("rsv2", range.clone(), bits(2, 1), (first >> 5) & 1)?,
        unit.make_bit_field("rsv3", range.clone(), bits(3, 1), (first >> 4) & 1)?,
        unit.make_bit_field("opcode", range.clone(), bits(4, 4), opcode)?,
    ];
    let masked = second & 0x80 != 0;
    let range = at + 1..at + 2;
    let size = [
        unit.make_bit_field("mask", range.clone(), bits(0, 1), masked)?,
        unit.make_bit_field("payload_length", range.clone(), bits(1, 7), second & 0x7F)?,
    ];
    let mut children = vec![
        packed(unit, "header", at..at + 1, first.into(), &head)?,
        packed(unit, "length", at + 1..at + 2, second.into(), &size)?,
    ];
    let mut cursor = at + 2;
    let mut length = u64::from(second & 0x7F);
    if length >= 126 {
        let width = if length == 126 { 2 } else { 8 };
        length = uint(unit, cursor, width)?;
        children.push(unit.make_field(
            "extended_payload_length",
            cursor..cursor + width,
            length,
        )?);
        cursor += width;
    }
    let mut key = [0u8; 4];
    if masked {
        key.copy_from_slice(unit.slice(cursor..cursor + 4)?);
        children.push(bytes(unit, "masking_key", cursor..cursor + 4)?);
        cursor += 4;
    }
    let whole = usize::try_from(length)
        .ok()
        .and_then(|length| cursor.checked_add(length))
        .unwrap_or(usize::MAX);
    let end = whole.min(unit.len());
    let body = cursor..end;
    let name = opcode_name(opcode);
    if whole > unit.len() {
        children.push(unit.make_payload(body, PayloadReason::Fragment, None)?);
    } else if !body.is_empty() {
        let data: Vec<u8> = unit
            .slice(body.clone())?
            .iter()
            .enumerate()
            .map(|(index, &byte)| if masked { byte ^ key[index % 4] } else { byte })
            .collect();
        if first & 0x40 != 0 {
            children.push(unit.make_payload(body, PayloadReason::Data, None)?);
        } else {
            match opcode {
                1 => children.push(unit.make_field(
                    "payload",
                    body,
                    String::from_utf8_lossy(&data).into_owned(),
                )?),
                8 if data.len() >= 2 => {
                    let code = u16::from_be_bytes([data[0], data[1]]);
                    children.push(unit.make_field("status_code", cursor..cursor + 2, code)?);
                    if data.len() > 2 {
                        children.push(unit.make_field(
                            "reason",
                            cursor + 2..end,
                            String::from_utf8_lossy(&data[2..]).into_owned(),
                        )?);
                    }
                }
                _ => children.push(unit.make_field("payload", body, hex(&data))?),
            }
        }
    }
    let message = unit.node(
        WireNode::Message,
        at..end,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text("code:websocket".into())),
        ],
        &children,
    )?;
    Ok((message, end))
}

/// An opcode's name (RFC 6455 §11.8).
fn opcode_name(opcode: u8) -> &'static str {
    match opcode {
        0 => "continuation",
        1 => "text",
        2 => "binary",
        8 => "close",
        9 => "ping",
        10 => "pong",
        _ => "frame",
    }
}
