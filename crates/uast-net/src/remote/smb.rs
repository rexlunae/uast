use super::{smb1, smb2};
use crate::wire::{bytes, each_message, uint};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// SMB: version 1 (CIFS, MS-SMB), versions 2 and 3 (MS-SMB2) and SMB 3's
/// encrypted and compressed messages, told apart by their first four
/// bytes. NetBIOS's session service hands SMB one message; on TCP port 445
/// each message follows a four-byte length, the direct-TCP frame, which is
/// a message holding it. SMB is little-endian, except the frame's length.
pub struct Smb;

/// The first bytes of each kind of SMB message.
const SIGNATURES: [&[u8]; 4] = [b"\xffSMB", b"\xfeSMB", b"\xfdSMB", b"\xfcSMB"];

impl Dissector for Smb {
    fn protocol(&self) -> GrammarName {
        "smb".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let framed = unit.bytes().first() == Some(&0)
            && unit
                .bytes()
                .get(4..8)
                .is_some_and(|signature| SIGNATURES.contains(&signature));
        if framed {
            return each_message(unit, 0, frame);
        }
        let len = unit.len();
        for node in messages(unit, 0..len)? {
            unit.message(node);
        }
        Ok(Handoff::none())
    }
}

/// One direct-TCP frame, and where it ends.
fn frame(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    if unit.u8(at)? != 0 {
        return Err(NetError::Malformed(
            "a direct-TCP frame's first byte".into(),
        ));
    }
    let length = uint(unit, at + 1, 3)? as usize;
    let mut children = vec![
        unit.make_field("zero", at..at + 1, 0u8)?,
        unit.make_field("stream_protocol_length", at + 1..at + 4, length as u64)?,
    ];
    let end = at + 4 + length;
    if end > unit.len() {
        children.push(unit.make_payload(at + 4..unit.len(), PayloadReason::Fragment, None)?);
        let len = unit.len();
        return Ok((message(unit, "direct_tcp", None, at..len, &children)?, len));
    }
    children.extend(messages(unit, at + 4..end)?);
    Ok((message(unit, "direct_tcp", None, at..end, &children)?, end))
}

/// The SMB messages filling `range`.
fn messages(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let signature = unit.slice(range.start..range.start + 4)?;
    match signature[0] {
        0xFF if signature == SIGNATURES[0] => Ok(vec![smb1::read(unit, range)?]),
        0xFE if signature == SIGNATURES[1] => smb2::read(unit, range),
        0xFD if signature == SIGNATURES[2] => Ok(vec![smb2::transform(unit, range)?]),
        0xFC if signature == SIGNATURES[3] => Ok(vec![smb2::compressed(unit, range)?]),
        _ => Err(NetError::Malformed(format!(
            "no SMB message begins {}",
            crate::address::hex(signature)
        ))),
    }
}

/// A little-endian number field of `width` bytes, and its value.
pub(super) fn le(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    width: usize,
) -> Result<(NodeId, u64), NetError> {
    let value = match width {
        1 => u64::from(unit.u8(at)?),
        2 => u64::from(unit.u16(at)?),
        4 => u64::from(unit.u32(at)?),
        _ => unit.u64(at)?,
    };
    Ok((unit.make_field(name, at..at + width, value)?, value))
}

/// A message in SMB's language, of `version` when it is known.
pub(super) fn message(
    unit: &mut UnitWriter<'_>,
    name: &str,
    version: Option<u8>,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    let language = match version {
        Some(version) => format!("code:smb@{version}"),
        None => "code:smb".into(),
    };
    unit.node(
        WireNode::Message,
        range,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text(language)),
        ],
        children,
    )
}

/// UTF-16LE text, as SMB writes names.
pub(super) fn utf16(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
) -> Result<NodeId, NetError> {
    let units: Vec<u16> = unit
        .slice(range.clone())?
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], *pair.get(1).unwrap_or(&0)]))
        .collect();
    let text = String::from_utf16_lossy(&units);
    unit.make_field(name, range, text)
}

/// A GUID's text form, its first three fields little-endian.
pub(super) fn guid(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<NodeId, NetError> {
    let b = unit.slice(at..at + 16)?;
    let text = format!(
        "{:08x}-{:04x}-{:04x}-{}-{}",
        u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        u16::from_le_bytes([b[4], b[5]]),
        u16::from_le_bytes([b[6], b[7]]),
        crate::address::hex(&b[8..10]),
        crate::address::hex(&b[10..16])
    );
    unit.make_field(name, at..at + 16, text)
}

/// Bytes kept as hexadecimal, when there are any.
pub(super) fn rest(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
    nodes: &mut Vec<NodeId>,
) -> Result<(), NetError> {
    if !range.is_empty() {
        nodes.push(bytes(unit, name, range)?);
    }
    Ok(())
}
