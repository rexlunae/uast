use crate::internet::bits;
use crate::wire::{bytes, each_message, packed};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// DNP3 (IEEE 1815) over TCP or UDP, little-endian.
///
/// Each link-layer frame is a message: its start bytes, length, control
/// (direction, primary, frame count and function), destination and
/// source, and the header's CRC; then the user data in blocks of up to
/// sixteen bytes, each followed by its CRC. The first block opens with the
/// transport header (final, first and sequence) and, in a frame that
/// starts a fragment, the application header: its control (first, final,
/// confirm, unsolicited and sequence), function and, in a response, the
/// internal indications. The objects stay bytes. Whether every CRC in the
/// unit is right is its `crc_valid`.
pub struct Dnp3;

impl Dissector for Dnp3 {
    fn protocol(&self) -> GrammarName {
        "dnp3".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut valid = true;
        let handoff = each_message(unit, 0, |unit, at| frame(unit, at, &mut valid))?;
        unit.attribute("crc_valid", valid);
        Ok(handoff)
    }
}

/// DNP3's CRC: polynomial 0x3D65, reflected, complemented.
fn crc(bytes: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &byte in bytes {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xA6BC
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn frame(
    unit: &mut UnitWriter<'_>,
    at: usize,
    valid: &mut bool,
) -> Result<(NodeId, usize), NetError> {
    if unit.slice(at..at + 2)? != [0x05, 0x64] {
        return Err(NetError::Malformed(format!("no DNP3 frame starts at {at}")));
    }
    let length = usize::from(unit.u8(at + 2)?);
    if length < 5 {
        return Err(NetError::Malformed(format!("a DNP3 length of {length}")));
    }
    let control = unit.u8(at + 3)?;
    let byte = at + 3..at + 4;
    let subfields = [
        unit.make_bit_field("dir", byte.clone(), bits(0, 1), control >> 7)?,
        unit.make_bit_field("prm", byte.clone(), bits(1, 1), control >> 6 & 1)?,
        unit.make_bit_field("fcb", byte.clone(), bits(2, 1), control >> 5 & 1)?,
        unit.make_bit_field("fcv", byte.clone(), bits(3, 1), control >> 4 & 1)?,
        unit.make_bit_field("function_code", byte.clone(), bits(4, 4), control & 0x0F)?,
    ];
    let mut children = vec![
        bytes(unit, "start", at..at + 2)?,
        unit.make_field("length", at + 2..at + 3, length as u64)?,
        packed(unit, "control", byte, control.into(), &subfields)?,
        unit.make_field("destination", at + 4..at + 6, unit.u16(at + 4)?)?,
        unit.make_field("source", at + 6..at + 8, unit.u16(at + 6)?)?,
    ];
    let header_crc = unit.u16(at + 8)?;
    *valid &= header_crc == crc(unit.slice(at..at + 8)?);
    children.push(unit.make_field("header_crc", at + 8..at + 10, header_crc)?);
    let data = length - 5;
    let end = at + 10 + data + 2 * data.div_ceil(16);
    if end > unit.len() {
        if at + 10 < unit.len() {
            children.push(unit.make_payload(at + 10..unit.len(), PayloadReason::Fragment, None)?);
        }
        let len = unit.len();
        return Ok((message(unit, "frame", at..len, &children)?, len));
    }
    let mut cursor = at + 10;
    let mut left = data;
    let mut first = true;
    while left > 0 {
        let size = left.min(16);
        let block = cursor..cursor + size;
        *valid &= unit.u16(block.end)? == crc(unit.slice(block.clone())?);
        let mut start = block.start;
        if first {
            start = headers(unit, block.clone(), &mut children)?;
            first = false;
        }
        if start < block.end {
            children.push(bytes(unit, "user_data", start..block.end)?);
        }
        children.push(unit.make_field(
            "data_crc",
            block.end..block.end + 2,
            unit.u16(block.end)?,
        )?);
        cursor = block.end + 2;
        left -= size;
    }
    let name = if data == 0 { "link" } else { "frame" };
    Ok((message(unit, name, at..end, &children)?, end))
}

/// The transport and application headers at the start of the first
/// block; returns where the objects begin.
fn headers(
    unit: &mut UnitWriter<'_>,
    block: Range<usize>,
    children: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    let at = block.start;
    let transport = unit.u8(at)?;
    let byte = at..at + 1;
    let subfields = [
        unit.make_bit_field("fin", byte.clone(), bits(0, 1), transport >> 7)?,
        unit.make_bit_field("fir", byte.clone(), bits(1, 1), transport >> 6 & 1)?,
        unit.make_bit_field("sequence", byte.clone(), bits(2, 6), transport & 0x3F)?,
    ];
    children.push(packed(
        unit,
        "transport_header",
        byte,
        transport.into(),
        &subfields,
    )?);
    let first_fragment = transport & 0x40 != 0;
    if !first_fragment || block.len() < 3 {
        return Ok(at + 1);
    }
    let control = unit.u8(at + 1)?;
    let byte = at + 1..at + 2;
    let subfields = [
        unit.make_bit_field("fir", byte.clone(), bits(0, 1), control >> 7)?,
        unit.make_bit_field("fin", byte.clone(), bits(1, 1), control >> 6 & 1)?,
        unit.make_bit_field("con", byte.clone(), bits(2, 1), control >> 5 & 1)?,
        unit.make_bit_field("uns", byte.clone(), bits(3, 1), control >> 4 & 1)?,
        unit.make_bit_field("sequence", byte.clone(), bits(4, 4), control & 0x0F)?,
    ];
    children.push(packed(
        unit,
        "application_control",
        byte,
        control.into(),
        &subfields,
    )?);
    let function = unit.u8(at + 2)?;
    children.push(unit.make_field("application_function", at + 2..at + 3, function)?);
    // Responses (129, 130) from the outstation carry internal indications.
    if matches!(function, 129 | 130) && block.len() >= 5 {
        children.push(unit.make_field(
            "internal_indications",
            at + 3..at + 5,
            unit.u16(at + 3)?,
        )?);
        return Ok(at + 5);
    }
    Ok(at + 3)
}

fn message(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    unit.node(
        WireNode::Message,
        range,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text("code:dnp3".into())),
        ],
        children,
    )
}
