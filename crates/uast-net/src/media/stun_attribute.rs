//! STUN's and TURN's attributes, each a type, a length and a value padded
//! to four bytes.

use super::stun::COOKIE;
use crate::address::{ipv4, ipv6};
use crate::wire::{bytes, number, text};
use crate::{NetError, UnitWriter};
use uast_core::NodeId;

/// The attribute at `at` of the message at `message`, as an option, and
/// where it ends.
pub(super) fn attribute(
    unit: &mut UnitWriter<'_>,
    message: usize,
    at: usize,
    limit: usize,
    modern: bool,
    fingerprints: &mut Option<bool>,
) -> Result<(NodeId, usize), NetError> {
    let kind = unit.u16(at)?;
    let length = usize::from(unit.u16(at + 2)?);
    let start = at + 4;
    let end = start + length;
    let padded = start + length.next_multiple_of(4);
    if padded > limit {
        return Err(NetError::Malformed(format!(
            "STUN attribute {kind:#06x} overruns"
        )));
    }
    if kind == 0x8028 && length == 4 {
        // CRC-32 of the message up to the fingerprint, XORed with "STUN".
        // Every fingerprint in the unit adds to one verdict, which the
        // unit states once.
        let fingerprint = unit.u32(start)?;
        let valid = crc32(unit.slice(message..at)?) ^ 0x5354_554E == fingerprint;
        *fingerprints = Some(fingerprints.unwrap_or(true) && valid);
    }
    let mut fields = vec![
        number(unit, "type", at, 2)?.0,
        number(unit, "length", at + 2, 2)?.0,
    ];
    let mark = unit.mark();
    match value(unit, message, kind, start..end, modern) {
        Ok(nodes) => fields.extend(nodes),
        Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
        Err(_) => {
            unit.rollback(mark);
            if length > 0 {
                fields.push(bytes(unit, "value", start..end)?);
            }
        }
    }
    if padded > end {
        fields.push(bytes(unit, "padding", end..padded)?);
    }
    let option = unit.make_option(kind, at..padded, &fields)?;
    Ok((option, padded))
}

fn value(
    unit: &mut UnitWriter<'_>,
    message: usize,
    kind: u16,
    range: std::ops::Range<usize>,
    modern: bool,
) -> Result<Vec<NodeId>, NetError> {
    let at = range.start;
    let size = range.len();
    Ok(match kind {
        0x0001 | 0x0004 | 0x0005 | 0x000B => address(unit, message, at, size, false)?,
        0x0020 | 0x0012 | 0x0016 | 0x8020 if modern => address(unit, message, at, size, true)?,
        0x0006 | 0x0014 | 0x0015 | 0x8022 | 0x0007 => vec![text(unit, "value", range)?],
        0x0009 => {
            let mut nodes = vec![
                bytes(unit, "reserved", at..at + 2)?,
                number(unit, "class", at + 2, 1)?.0,
                number(unit, "number", at + 3, 1)?.0,
            ];
            if size > 4 {
                nodes.push(text(unit, "reason", at + 4..range.end)?);
            }
            nodes
        }
        0x000C if size == 4 => vec![
            number(unit, "channel_number", at, 2)?.0,
            bytes(unit, "rffu", at + 2..at + 4)?,
        ],
        0x000D | 0x0024 if size == 4 => vec![number(unit, "value", at, 4)?.0],
        0x0019 if size == 4 => vec![
            number(unit, "protocol", at, 1)?.0,
            bytes(unit, "rffu", at + 1..at + 4)?,
        ],
        0x8029 | 0x802A if size == 8 => vec![number(unit, "tie_breaker", at, 8)?.0],
        0x0025 if size == 0 => Vec::new(),
        0x8028 if size == 4 => vec![number(unit, "fingerprint", at, 4)?.0],
        0x0013 if size > 0 => vec![unit.make_payload(range, crate::PayloadReason::Data, None)?],
        _ => return Err(NetError::Malformed("kept as bytes".into())),
    })
}

/// An address attribute: family, port and address, unmasked when XORed.
fn address(
    unit: &mut UnitWriter<'_>,
    message: usize,
    at: usize,
    size: usize,
    xor: bool,
) -> Result<Vec<NodeId>, NetError> {
    let family = unit.u8(at + 1)?;
    let width = match (family, size) {
        (1, 8) => 4,
        (2, 20) => 16,
        _ => return Err(NetError::Malformed("a STUN address".into())),
    };
    let mut port = unit.u16(at + 2)?;
    let mut address = unit.slice(at + 4..at + 4 + width)?.to_vec();
    if xor {
        port ^= (COOKIE >> 16) as u16;
        let mut mask = COOKIE.to_be_bytes().to_vec();
        mask.extend_from_slice(unit.slice(message + 8..message + 20)?);
        for (byte, key) in address.iter_mut().zip(mask) {
            *byte ^= key;
        }
    }
    let text = if width == 4 {
        ipv4(&address)
    } else {
        ipv6(&address)
    }
    .expect("sized");
    let (port_name, address_name) = if xor {
        ("x_port", "x_address")
    } else {
        ("port", "address")
    };
    Ok(vec![
        bytes(unit, "reserved", at..at + 1)?,
        number(unit, "family", at + 1, 1)?.0,
        unit.make_field(port_name, at + 2..at + 4, port)?,
        unit.make_field(address_name, at + 4..at + 4 + width, text)?,
    ])
}

/// CRC-32 (ISO 3309), as FINGERPRINT uses.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
