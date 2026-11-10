use super::message;
use crate::internet::bits;
use crate::wire::{bytes, number, packed};
use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::{GrammarName, NodeId};

/// X.25's packet layer (ITU-T X.25, obsolete): the general format
/// identifier with its qualifier, delivery-confirmation and modulo bits,
/// the logical channel, and the packet type. A data packet's type byte
/// packs P(R), the more-data bit and P(S) (two bytes of them under modulo
/// 128) and its user data is the payload; receive-ready, receive-not-ready
/// and reject carry P(R). A call request or acceptance holds the calling
/// and called addresses in BCD, the facilities and the call user data;
/// clearing, resetting and restarting carry a cause and a diagnostic. Each
/// packet is one message.
pub struct X25;

impl Dissector for X25 {
    fn protocol(&self) -> GrammarName {
        "x25".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let first = unit.u8(0)?;
        let modulo = match (first >> 4) & 0b11 {
            0b01 => 8,
            0b10 => 128,
            other => {
                return Err(NetError::Malformed(format!(
                    "an X.25 general format identifier with modulo bits {other:02b}"
                )));
            }
        };
        let head = 0..1;
        let subfields = [
            unit.make_bit_field("qualifier", head.clone(), bits(0, 1), first >> 7)?,
            unit.make_bit_field(
                "delivery_confirmation",
                head.clone(),
                bits(1, 1),
                (first >> 6) & 1,
            )?,
            unit.make_bit_field("modulo", head.clone(), bits(2, 2), (first >> 4) & 3)?,
            unit.make_bit_field(
                "logical_channel_group",
                head.clone(),
                bits(4, 4),
                first & 0x0F,
            )?,
        ];
        let mut children = vec![packed(
            unit,
            "general_format",
            head,
            first.into(),
            &subfields,
        )?];
        // The channel number is the group's four bits and the next byte.
        let channel = u16::from(first & 0x0F) << 8 | u16::from(unit.u8(1)?);
        children.push(unit.make_field("logical_channel", 0..2, channel)?);
        let kind = unit.u8(2)?;
        let len = unit.len();
        if kind & 1 == 0 {
            let at = data_sequence(unit, &mut children, kind, modulo)?;
            let msg = message(unit, "data", "code:x25", 0..at, &children)?;
            unit.message(msg);
            return Ok(Handoff::opaque(at..len, PayloadReason::Data));
        }
        let flow = match kind & 0x1F {
            0x01 => Some("receive_ready"),
            0x05 => Some("receive_not_ready"),
            0x09 => Some("reject"),
            _ => None,
        };
        let (name, end) = if let Some(name) = flow.filter(|_| modulo == 8 || kind & 0xE0 == 0) {
            let at = receive_sequence(unit, &mut children, kind, modulo)?;
            (name, at)
        } else {
            children.push(number(unit, "packet_type", 2, 1)?.0);
            let name = packet_name(kind)
                .ok_or_else(|| NetError::Malformed(format!("X.25 packet type {kind:#04x}")))?;
            let end = match kind {
                0x0B | 0x0F => call(unit, &mut children, 3, len)?,
                0x13 | 0x17 | 0x1B | 0xFB if len > 3 => {
                    children.push(number(unit, "cause", 3, 1)?.0);
                    if len > 4 {
                        children.push(number(unit, "diagnostic", 4, 1)?.0);
                    }
                    let at = len.min(5);
                    if kind == 0x13 {
                        // A clear request may go on with addresses,
                        // facilities and clear user data.
                        call(unit, &mut children, at, len)?
                    } else {
                        at
                    }
                }
                0x23 if len > 3 => {
                    children.push(bytes(unit, "interrupt_user_data", 3..len)?);
                    len
                }
                0xF1 if len > 3 => {
                    children.push(number(unit, "diagnostic", 3, 1)?.0);
                    4
                }
                _ => 3,
            };
            (name, end)
        };
        if end < len {
            children.push(bytes(unit, "data", end..len)?);
        }
        let msg = message(unit, name, "code:x25", 0..len, &children)?;
        unit.message(msg);
        Ok(Handoff::none())
    }
}

/// A data packet's P(R), M and P(S) from byte 2, and where its user data
/// starts.
fn data_sequence(
    unit: &mut UnitWriter<'_>,
    children: &mut Vec<NodeId>,
    kind: u8,
    modulo: u8,
) -> Result<usize, NetError> {
    if modulo == 8 {
        let head = 2..3;
        let subfields = [
            unit.make_bit_field("receive_sequence", head.clone(), bits(0, 3), kind >> 5)?,
            unit.make_bit_field("more_data", head.clone(), bits(3, 1), (kind >> 4) & 1)?,
            unit.make_bit_field("send_sequence", head.clone(), bits(4, 3), (kind >> 1) & 7)?,
            unit.make_bit_field("data_indicator", head.clone(), bits(7, 1), kind & 1)?,
        ];
        children.push(packed(unit, "packet_type", head, kind.into(), &subfields)?);
        Ok(3)
    } else {
        let second = unit.u8(3)?;
        let head = 2..4;
        let word = u16::from(kind) << 8 | u16::from(second);
        let subfields = [
            unit.make_bit_field("send_sequence", head.clone(), bits(0, 7), kind >> 1)?,
            unit.make_bit_field("data_indicator", head.clone(), bits(7, 1), kind & 1)?,
            unit.make_bit_field("receive_sequence", head.clone(), bits(8, 7), second >> 1)?,
            unit.make_bit_field("more_data", head.clone(), bits(15, 1), second & 1)?,
        ];
        children.push(packed(unit, "packet_type", head, word.into(), &subfields)?);
        Ok(4)
    }
}

/// A flow-control packet's P(R) and type from byte 2, and where it ends.
fn receive_sequence(
    unit: &mut UnitWriter<'_>,
    children: &mut Vec<NodeId>,
    kind: u8,
    modulo: u8,
) -> Result<usize, NetError> {
    if modulo == 8 {
        let head = 2..3;
        let subfields = [
            unit.make_bit_field("receive_sequence", head.clone(), bits(0, 3), kind >> 5)?,
            unit.make_bit_field("type", head.clone(), bits(3, 5), kind & 0x1F)?,
        ];
        children.push(packed(unit, "packet_type", head, kind.into(), &subfields)?);
        Ok(3)
    } else {
        children.push(number(unit, "packet_type", 2, 1)?.0);
        let second = unit.u8(3)?;
        let head = 3..4;
        let subfields = [
            unit.make_bit_field("receive_sequence", head.clone(), bits(0, 7), second >> 1)?,
            unit.make_bit_field("reserved", head.clone(), bits(7, 1), second & 1)?,
        ];
        children.push(packed(
            unit,
            "receive_sequence",
            head,
            second.into(),
            &subfields,
        )?);
        Ok(4)
    }
}

/// A call's address block, facilities and call user data from `at`, and
/// where they end. A packet may stop after its addresses.
fn call(
    unit: &mut UnitWriter<'_>,
    children: &mut Vec<NodeId>,
    at: usize,
    len: usize,
) -> Result<usize, NetError> {
    if at >= len {
        return Ok(at);
    }
    let lengths = unit.u8(at)?;
    let calling = usize::from(lengths >> 4);
    let called = usize::from(lengths & 0x0F);
    let head = at..at + 1;
    let subfields = [
        unit.make_bit_field(
            "calling_address_length",
            head.clone(),
            bits(0, 4),
            calling as u64,
        )?,
        unit.make_bit_field(
            "called_address_length",
            head.clone(),
            bits(4, 4),
            called as u64,
        )?,
    ];
    children.push(packed(
        unit,
        "address_lengths",
        head,
        lengths.into(),
        &subfields,
    )?);
    let digits = calling + called;
    let start = at + 1;
    let end = start + digits.div_ceil(2);
    let raw = unit.slice(start..end)?;
    let text: String = raw
        .iter()
        .flat_map(|&byte| [byte >> 4, byte & 0x0F])
        .take(digits)
        .map(|digit| char::from_digit(u32::from(digit), 16).unwrap_or('?'))
        .collect();
    if digits > 0 {
        // The called address comes first in the block, then the calling,
        // one digit to a nibble.
        let (called_text, calling_text) = text.split_at(called);
        let mut addresses = Vec::new();
        for (name, offset, count, digits) in [
            ("called_address", 0, called, called_text),
            ("calling_address", called, calling, calling_text),
        ] {
            if count > 0 {
                let range = bits(4 * offset as u32, 4 * count as u32);
                addresses.push(unit.make_bit_field(name, start..end, range, digits.to_string())?);
            }
        }
        children.push(crate::wire::group(
            unit,
            "addresses",
            start..end,
            &addresses,
        )?);
    }
    if end >= len {
        return Ok(end);
    }
    let (length_field, facilities) = number(unit, "facilities_length", end, 1)?;
    children.push(length_field);
    let stop = end + 1 + facilities as usize;
    unit.slice(end + 1..stop)?;
    if facilities > 0 {
        children.push(bytes(unit, "facilities", end + 1..stop)?);
    }
    if stop < len {
        children.push(bytes(unit, "call_user_data", stop..len)?);
    }
    Ok(len)
}

/// The name of packet type `kind`.
fn packet_name(kind: u8) -> Option<&'static str> {
    Some(match kind {
        0x0B => "call_request",
        0x0F => "call_accepted",
        0x13 => "clear_request",
        0x17 => "clear_confirmation",
        0x1B => "reset_request",
        0x1F => "reset_confirmation",
        0x23 => "interrupt",
        0x27 => "interrupt_confirmation",
        0xF1 => "diagnostic",
        0xF3 => "registration_request",
        0xF7 => "registration_confirmation",
        0xFB => "restart_request",
        0xFF => "restart_confirmation",
        _ => return None,
    })
}
