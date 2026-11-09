use super::ssh_messages::{body, name};
use crate::wire::{bytes, number, or_bytes, uint};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// SSH 1 and 2 (RFC 4253, and the SSH 1.5 draft), up to the point of
/// encryption.
///
/// A side opens with its identification line, `SSH-2.0-OpenSSH_9.6`, read
/// into its protocol version, software version and comments; a server may
/// send other lines first. Binary packets follow, each a message whose
/// `language` names its protocol version.
///
/// SSH 2 packets are a length, a padding length, the payload and the
/// padding; the key exchange messages — KEXINIT's name-lists of algorithms,
/// the Diffie–Hellman and ECDH exchange with the server's host key and
/// signature, group exchange — and the transport layer's disconnect,
/// ignore, debug and service messages are read, and once a side sends
/// NEWKEYS, everything after is sealed. SSH 1 packets are a length, padding
/// to eight bytes, a type, data and a CRC-32, which is checked; the
/// server's public key and the client's session key are the last packets
/// in the clear.
///
/// Bytes with no identification line that do not open with a packet in
/// the clear are taken as sealed: a capture that missed the start.
pub struct Ssh;

/// A packet longer than this is no packet in the clear (RFC 4253 §6.1 asks
/// for at least 35000 bytes; KEXINIT and host keys stay well below this).
const LONGEST: u64 = 256 * 1024;

impl Dissector for Ssh {
    fn protocol(&self) -> GrammarName {
        "ssh".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (mut at, major) = identification(unit)?;
        let mut sealed = false;
        while at < unit.len() {
            if sealed {
                return Ok(Handoff::opaque(at..unit.len(), PayloadReason::Encrypted));
            }
            let mark = unit.mark();
            let read = if major == 1 {
                version1(unit, at, &mut sealed)
            } else {
                version2(unit, at, &mut sealed)
            };
            match read {
                Ok((message, end)) => {
                    unit.message(message);
                    at = end;
                }
                Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
                // No packet in the clear here: what follows is sealed.
                Err(_) => {
                    unit.rollback(mark);
                    return Ok(Handoff::opaque(at..unit.len(), PayloadReason::Encrypted));
                }
            }
        }
        Ok(Handoff::none())
    }
}

/// The lines a side opens with, when the bytes open with them: any lines a
/// server sends first, then the identification line. Returns where the
/// packets start and the protocol version they are in.
fn identification(unit: &mut UnitWriter<'_>) -> Result<(usize, u8), NetError> {
    let bytes = unit.bytes();
    let mut starts = vec![0];
    let mut at = 0;
    // An identification line is at most 255 bytes; allow a short banner.
    while at < bytes.len().min(8 * 1024) && !bytes[at..].starts_with(b"SSH-") {
        let Some(newline) = bytes[at..].iter().position(|&byte| byte == b'\n') else {
            return Ok((0, 2));
        };
        if !bytes[at..at + newline]
            .iter()
            .all(|&byte| byte == b'\r' || byte == b'\t' || (b' '..=b'~').contains(&byte))
        {
            return Ok((0, 2));
        }
        at += newline + 1;
        starts.push(at);
    }
    if !bytes[at..].starts_with(b"SSH-") {
        return Ok((0, 2));
    }
    let Some(newline) = bytes[at..].iter().position(|&byte| byte == b'\n') else {
        return Err(NetError::Truncated {
            offset: at,
            needed: 1,
            available: 0,
        });
    };
    for pair in starts.windows(2) {
        let line = pair[0]..pair[1];
        let node = line_field(unit, "banner", line.clone())?;
        let message = unit.node(
            WireNode::Message,
            line,
            vec![("name", FieldValue::Text("banner".into()))],
            &[node],
        )?;
        unit.message(message);
    }
    let end = at + newline + 1;
    let content = trim(bytes, at..end);
    let line = &bytes[content.clone()];
    // SSH-protoversion-softwareversion SP comments
    let dash = line[4..]
        .iter()
        .position(|&byte| byte == b'-')
        .map(|offset| offset + 4)
        .ok_or_else(|| {
            NetError::Malformed("an SSH identification line names no software".into())
        })?;
    let proto = content.start + 4..content.start + dash;
    let rest = content.start + dash + 1..content.end;
    let space = bytes[rest.clone()].iter().position(|&byte| byte == b' ');
    let software = match space {
        Some(offset) => rest.start..rest.start + offset,
        None => rest.clone(),
    };
    let proto_text = String::from_utf8_lossy(&bytes[proto.clone()]).into_owned();
    // 1.99 speaks both, and goes on in 2.
    let major = match proto_text.as_str() {
        "1.99" => 2,
        text if text.starts_with("1.") => 1,
        _ => 2,
    };
    let mut children = vec![
        unit.make_field("proto_version", proto, proto_text)?,
        unit.make_field(
            "software_version",
            software.clone(),
            String::from_utf8_lossy(&bytes[software.clone()]).into_owned(),
        )?,
    ];
    if let Some(offset) = space {
        let comments = rest.start + offset + 1..rest.end;
        if !comments.is_empty() {
            children.push(unit.make_field(
                "comments",
                comments.clone(),
                String::from_utf8_lossy(&bytes[comments]).into_owned(),
            )?);
        }
    }
    let field = unit.node(
        WireNode::Field,
        at..end,
        vec![
            ("name", FieldValue::Text("identification".into())),
            (
                "value",
                FieldValue::Text(String::from_utf8_lossy(line).into_owned()),
            ),
        ],
        &children,
    )?;
    let message = unit.node(
        WireNode::Message,
        at..end,
        vec![
            ("name", FieldValue::Text("identification".into())),
            ("language", FieldValue::Text(format!("code:ssh@{major}"))),
        ],
        &[field],
    )?;
    unit.message(message);
    Ok((end, major))
}

/// A line without its line ending.
fn trim(bytes: &[u8], line: Range<usize>) -> Range<usize> {
    let mut end = line.end;
    while end > line.start && matches!(bytes[end - 1], b'\r' | b'\n') {
        end -= 1;
    }
    line.start..end
}

/// A whole line, its ending included, as a text field of the line without it.
fn line_field(
    unit: &mut UnitWriter<'_>,
    name: &str,
    line: Range<usize>,
) -> Result<NodeId, NetError> {
    let content = trim(unit.bytes(), line.clone());
    let value = String::from_utf8_lossy(&unit.bytes()[content]).into_owned();
    unit.make_field(name, line, value)
}

/// An SSH 2 binary packet in the clear (RFC 4253 §6), and where it ends.
fn version2(
    unit: &mut UnitWriter<'_>,
    at: usize,
    sealed: &mut bool,
) -> Result<(NodeId, usize), NetError> {
    let length = uint(unit, at, 4)?;
    let padding = uint(unit, at + 4, 1)?;
    if length > LONGEST || padding < 4 || padding + 2 > length || !(length + 4).is_multiple_of(8) {
        return Err(NetError::Malformed(format!(
            "no SSH packet in the clear has length {length} and padding {padding}"
        )));
    }
    let mut children = vec![
        number(unit, "packet_length", at, 4)?.0,
        number(unit, "padding_length", at + 4, 1)?.0,
    ];
    let end = at + 4 + length as usize;
    if end > unit.len() {
        children.push(unit.make_payload(at + 5..unit.len(), PayloadReason::Fragment, None)?);
        let message = unit.node(
            WireNode::Message,
            at..unit.len(),
            vec![
                ("name", FieldValue::Text("packet".into())),
                ("language", FieldValue::Text("code:ssh@2".into())),
            ],
            &children,
        )?;
        return Ok((message, unit.len()));
    }
    let payload = at + 5..end - padding as usize;
    let kind = unit.u8(payload.start)?;
    children.push(number(unit, "message_number", payload.start, 1)?.0);
    let data = payload.start + 1..payload.end;
    let read = data.clone();
    let (nodes, title) = {
        let mut title = name(kind);
        let nodes = or_bytes(unit, "data", data, |unit| {
            let (nodes, named) = body(unit, kind, read)?;
            if let Some(named) = named {
                title = named;
            }
            Ok(nodes)
        })?;
        (nodes, title)
    };
    children.extend(nodes);
    children.push(bytes(unit, "padding", payload.end..end)?);
    if kind == 21 {
        *sealed = true;
    }
    let message = unit.node(
        WireNode::Message,
        at..end,
        vec![
            ("name", FieldValue::Text(title.into())),
            ("language", FieldValue::Text("code:ssh@2".into())),
        ],
        &children,
    )?;
    Ok((message, end))
}

/// An SSH 1 binary packet in the clear, and where it ends: a length, one
/// to eight bytes of padding bringing the rest to a multiple of eight, the
/// type, the data and a CRC-32 of padding, type and data.
fn version1(
    unit: &mut UnitWriter<'_>,
    at: usize,
    sealed: &mut bool,
) -> Result<(NodeId, usize), NetError> {
    let length = uint(unit, at, 4)?;
    if !(5..=LONGEST).contains(&length) {
        return Err(NetError::Malformed(format!(
            "no SSH 1 packet has length {length}"
        )));
    }
    let padding = 8 - (length as usize % 8);
    let start = at + 4;
    let end = start + padding + length as usize;
    if end > unit.len() {
        return Err(NetError::Truncated {
            offset: start,
            needed: padding + length as usize,
            available: unit.len() - start,
        });
    }
    let kind = unit.u8(start + padding)?;
    // The server's public key and the client's session key come before
    // encryption starts; every other packet comes after.
    if !matches!(kind, 2 | 3) {
        return Err(NetError::Malformed(format!(
            "SSH 1 packet type {kind} is sealed"
        )));
    }
    let checked = start..end - 4;
    let crc = uint(unit, end - 4, 4)? as u32;
    let mut children = vec![
        number(unit, "packet_length", at, 4)?.0,
        bytes(unit, "padding", start..start + padding)?,
        number(unit, "packet_type", start + padding, 1)?.0,
    ];
    if start + padding + 1 < end - 4 {
        children.push(bytes(unit, "data", start + padding + 1..end - 4)?);
    }
    children.push(number(unit, "crc", end - 4, 4)?.0);
    *sealed = true;
    let name = if kind == 2 {
        "public_key"
    } else {
        "session_key"
    };
    let valid = crc32(unit.slice(checked)?) == crc;
    let message = unit.node(
        WireNode::Message,
        at..end,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text("code:ssh@1".into())),
            ("crc_valid", FieldValue::Flag(valid)),
        ],
        &children,
    )?;
    Ok((message, end))
}

/// The CRC-32 SSH 1 computes: Ethernet's polynomial, reflected, but
/// starting from zero and not inverted at the end.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    crc
}
