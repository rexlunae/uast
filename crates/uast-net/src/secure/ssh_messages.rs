//! The SSH 2 transport layer's messages in the clear (RFC 4253 §11–12,
//! RFC 4419, RFC 5656): what each holds after its message number.

use super::wire::{bytes, fills, group, number, uint, vector};
use crate::{NetError, UnitWriter};
use std::ops::Range;
use uast_core::NodeId;

/// The ten algorithm name-lists of a KEXINIT, in order.
const NAME_LISTS: [&str; 10] = [
    "kex_algorithms",
    "server_host_key_algorithms",
    "encryption_algorithms_client_to_server",
    "encryption_algorithms_server_to_client",
    "mac_algorithms_client_to_server",
    "mac_algorithms_server_to_client",
    "compression_algorithms_client_to_server",
    "compression_algorithms_server_to_client",
    "languages_client_to_server",
    "languages_server_to_client",
];

/// A message's name from its number.
pub(super) fn name(kind: u8) -> &'static str {
    match kind {
        1 => "disconnect",
        2 => "ignore",
        3 => "unimplemented",
        4 => "debug",
        5 => "service_request",
        6 => "service_accept",
        7 => "ext_info",
        20 => "kexinit",
        21 => "newkeys",
        30 => "kexdh_init",
        31 => "kexdh_reply",
        32 => "kex_dh_gex_init",
        33 => "kex_dh_gex_reply",
        34 => "kex_dh_gex_request",
        _ => "message",
    }
}

/// The message's contents after its number, which must fill `data`, and a
/// better name for it when its contents tell: number 31 is a group
/// exchange's group when it holds two strings, not three.
pub(super) fn body(
    unit: &mut UnitWriter<'_>,
    kind: u8,
    data: Range<usize>,
) -> Result<(Vec<NodeId>, Option<&'static str>), NetError> {
    let mut nodes = Vec::new();
    let mut at = data.start;
    let mut renamed = None;
    match kind {
        1 => {
            nodes.push(number(unit, "reason_code", at, 4)?.0);
            at += 4;
            at = text_strings(
                unit,
                at,
                data.end,
                &["description", "language_tag"],
                &mut nodes,
            )?;
        }
        2 => at = string(unit, "data", at, data.end, false, &mut nodes)?,
        3 => {
            nodes.push(number(unit, "sequence_number", at, 4)?.0);
            at += 4;
        }
        4 => {
            nodes.push(number(unit, "always_display", at, 1)?.0);
            at = text_strings(
                unit,
                at + 1,
                data.end,
                &["message", "language_tag"],
                &mut nodes,
            )?;
        }
        5 | 6 => at = text_strings(unit, at, data.end, &["service_name"], &mut nodes)?,
        20 => {
            nodes.push(bytes(unit, "cookie", at..at + 16)?);
            at += 16;
            for list in NAME_LISTS {
                at = name_list(unit, list, at, data.end, &mut nodes)?;
            }
            nodes.push(number(unit, "first_kex_packet_follows", at, 1)?.0);
            nodes.push(number(unit, "reserved", at + 1, 4)?.0);
            at += 5;
        }
        21 => {}
        30 | 32 => at = string(unit, "public_key", at, data.end, false, &mut nodes)?,
        31 | 33 => {
            let strings = count_strings(unit, data.clone());
            if kind == 31 && strings == Some(2) {
                renamed = Some("kex_dh_gex_group");
                at = string(unit, "prime", at, data.end, false, &mut nodes)?;
                at = string(unit, "generator", at, data.end, false, &mut nodes)?;
            } else {
                at = typed(unit, "host_key", at, data.end, &mut nodes)?;
                at = string(unit, "public_key", at, data.end, false, &mut nodes)?;
                at = typed(unit, "signature", at, data.end, &mut nodes)?;
            }
        }
        34 => {
            for field in ["min", "n", "max"] {
                nodes.push(number(unit, field, at, 4)?.0);
                at += 4;
            }
        }
        _ => {
            if !data.is_empty() {
                nodes.push(bytes(unit, "data", data.clone())?);
            }
            at = data.end;
        }
    }
    fills("an SSH message", at, data.end)?;
    Ok((nodes, renamed))
}

/// How many strings fill `data` exactly, if strings do.
fn count_strings(unit: &UnitWriter<'_>, data: Range<usize>) -> Option<usize> {
    let mut at = data.start;
    let mut count = 0;
    while at < data.end {
        let length = usize::try_from(uint(unit, at, 4).ok()?).ok()?;
        at = at.checked_add(4 + length)?;
        count += 1;
    }
    (at == data.end).then_some(count)
}

/// A string: a four-byte length and its bytes, as text or as bytes.
fn string(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    limit: usize,
    as_text: bool,
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    let (length, contents) = vector(unit, at, 4, limit)?;
    let mut children = vec![length];
    if !contents.is_empty() {
        let value = if as_text {
            let value = String::from_utf8_lossy(unit.slice(contents.clone())?).into_owned();
            unit.make_field("value", contents.clone(), value)?
        } else {
            bytes(unit, "value", contents.clone())?
        };
        children.push(value);
    }
    nodes.push(group(unit, name, at..contents.end, &children)?);
    Ok(contents.end)
}

fn text_strings(
    unit: &mut UnitWriter<'_>,
    mut at: usize,
    limit: usize,
    names: &[&str],
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    for name in names {
        at = string(unit, name, at, limit, true, nodes)?;
    }
    Ok(at)
}

/// A name-list (RFC 4251 §5): a string of comma-separated names, each a field.
fn name_list(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    limit: usize,
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    let (length, contents) = vector(unit, at, 4, limit)?;
    let mut children = vec![length];
    let mut start = contents.start;
    let list = unit.slice(contents.clone())?;
    if !list.is_empty() {
        for piece in list.split(|&byte| byte == b',') {
            let end = start + piece.len();
            let value = String::from_utf8_lossy(piece).into_owned();
            children.push(unit.make_field("name", start..end, value)?);
            start = end + 1;
        }
    }
    nodes.push(group(unit, name, at..contents.end, &children)?);
    Ok(contents.end)
}

/// A key or signature blob (RFC 4253 §6.6): a string that opens with a
/// string naming its format, `ssh-ed25519`, followed by bytes that format
/// defines.
fn typed(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    limit: usize,
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    let (length, contents) = vector(unit, at, 4, limit)?;
    let mut children = vec![length];
    let mut inner = Vec::new();
    let mark = unit.mark();
    let format = string(
        unit,
        "format",
        contents.start,
        contents.end,
        true,
        &mut inner,
    );
    match format {
        Ok(end) => {
            children.extend(inner);
            if end < contents.end {
                children.push(bytes(unit, "data", end..contents.end)?);
            }
        }
        Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
        Err(_) => {
            unit.rollback(mark);
            if !contents.is_empty() {
                children.push(bytes(unit, "value", contents.clone())?);
            }
        }
    }
    nodes.push(group(unit, name, at..contents.end, &children)?);
    Ok(contents.end)
}
