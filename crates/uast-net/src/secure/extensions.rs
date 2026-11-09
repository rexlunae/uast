//! TLS hello extensions (RFC 8446 §4.2): each a type, a length and data,
//! read for the extensions that name the server, the application protocol,
//! the versions, groups and signature schemes offered, and the key shares;
//! other data stays bytes.

use super::side::Side;
use super::versions::{extension_name, version_text};
use crate::wire::{bytes, group, number, or_bytes, text, uint, vector};
use crate::{FieldValue, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{NodeId, WireNode};

/// The extensions block at `at`, a two-byte length and then extensions,
/// which must end by `limit`. Returns the block and where it ends.
pub(super) fn extensions(
    unit: &mut UnitWriter<'_>,
    at: usize,
    limit: usize,
    side: Side,
) -> Result<(NodeId, usize), NetError> {
    let (length, contents) = vector(unit, at, 2, limit)?;
    let mut children = vec![length];
    let mut cursor = contents.start;
    while cursor < contents.end {
        let (kind_field, kind) = number(unit, "type", cursor, 2)?;
        let (data_length, data) = vector(unit, cursor + 2, 2, contents.end)?;
        let kind = kind as u16;
        let mut fields = vec![kind_field, data_length];
        let read = data.clone();
        fields.extend(or_bytes(unit, "data", data.clone(), |unit| {
            extension(unit, kind, read, side)
        })?);
        children.push(unit.node(
            WireNode::Option,
            cursor..data.end,
            vec![
                ("kind", FieldValue::from(kind)),
                ("name", FieldValue::Text(extension_name(kind).to_string())),
            ],
            &fields,
        )?);
        cursor = data.end;
    }
    Ok((
        group(unit, "extensions", at..contents.end, &children)?,
        contents.end,
    ))
}

/// One extension's data, which must fill `range`.
fn extension(
    unit: &mut UnitWriter<'_>,
    kind: u16,
    range: Range<usize>,
    side: Side,
) -> Result<Vec<NodeId>, NetError> {
    if range.is_empty() {
        return Ok(Vec::new());
    }
    match (kind, side) {
        (0, _) => server_names(unit, range),
        (10, _) => list(unit, range, 2, |unit, at| number_item(unit, "group", at, 2)),
        (11, _) => list(unit, range, 1, |unit, at| {
            number_item(unit, "format", at, 1)
        }),
        (13 | 50, _) => list(unit, range, 2, |unit, at| {
            number_item(unit, "scheme", at, 2)
        }),
        (16, _) => list(unit, range, 2, |unit, at| {
            let (length, name) = vector(unit, at, 1, usize::MAX)?;
            let value = text(unit, "protocol", name.clone())?;
            Ok((
                group(unit, "protocol_name", at..name.end, &[length, value])?,
                name.end,
            ))
        }),
        (43, Side::Client) => list(unit, range, 1, version_item),
        (43, Side::Server) => whole(unit, range, version_item),
        (45, _) => list(unit, range, 1, |unit, at| number_item(unit, "mode", at, 1)),
        (51, Side::Client) => list(unit, range, 2, key_share),
        // A HelloRetryRequest names only the group it wants.
        (51, Side::Server) if range.len() == 2 => {
            whole(unit, range, |unit, at| number_item(unit, "group", at, 2))
        }
        (51, Side::Server) => whole(unit, range, key_share),
        (65281, _) => whole(unit, range, |unit, at| {
            let (length, contents) = vector(unit, at, 1, usize::MAX)?;
            let mut children = vec![length];
            if !contents.is_empty() {
                children.push(bytes(unit, "value", contents.clone())?);
            }
            let node = group(unit, "renegotiated_connection", at..contents.end, &children)?;
            Ok((node, contents.end))
        }),
        _ => Ok(vec![bytes(unit, "data", range)?]),
    }
}

/// A list with a `width`-byte length that fills `range`, of items `item` reads.
fn list(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
    width: usize,
    item: impl Fn(&mut UnitWriter<'_>, usize) -> Result<(NodeId, usize), NetError>,
) -> Result<Vec<NodeId>, NetError> {
    let (length, contents) = vector(unit, range.start, width, range.end)?;
    if contents.end != range.end {
        return Err(NetError::Malformed(format!(
            "a list ends at {} inside its extension, which ends at {}",
            contents.end, range.end
        )));
    }
    let mut nodes = vec![length];
    let mut at = contents.start;
    while at < contents.end {
        let (node, end) = item(unit, at)?;
        if end > contents.end {
            return Err(NetError::Malformed(format!(
                "an item at {at} overruns its list"
            )));
        }
        nodes.push(node);
        at = end;
    }
    Ok(nodes)
}

/// One item that fills `range` exactly.
fn whole(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
    item: impl Fn(&mut UnitWriter<'_>, usize) -> Result<(NodeId, usize), NetError>,
) -> Result<Vec<NodeId>, NetError> {
    let (node, end) = item(unit, range.start)?;
    if end != range.end {
        return Err(NetError::Malformed(format!(
            "an item ends at {end} inside its extension, which ends at {}",
            range.end
        )));
    }
    Ok(vec![node])
}

fn number_item(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    width: usize,
) -> Result<(NodeId, usize), NetError> {
    Ok((number(unit, name, at, width)?.0, at + width))
}

fn version_item(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let value = uint(unit, at, 2)? as u16;
    Ok((
        unit.make_field("version", at..at + 2, version_text(value))?,
        at + 2,
    ))
}

/// A key share: a group and the key exchange bytes for it.
fn key_share(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let (named_group, _) = number(unit, "group", at, 2)?;
    let (length, key) = vector(unit, at + 2, 2, usize::MAX)?;
    let mut children = vec![named_group, length];
    if !key.is_empty() {
        children.push(bytes(unit, "key_exchange", key.clone())?);
    }
    Ok((
        group(unit, "key_share_entry", at..key.end, &children)?,
        key.end,
    ))
}

/// The server names a client asks for: each a type and, for a host name (0),
/// the name.
fn server_names(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    list(unit, range, 2, |unit, at| {
        let (kind, name_type) = number(unit, "name_type", at, 1)?;
        let (length, name) = vector(unit, at + 1, 2, usize::MAX)?;
        let value = if name_type == 0 {
            text(unit, "host_name", name.clone())?
        } else {
            bytes(unit, "name", name.clone())?
        };
        Ok((
            group(
                unit,
                "server_name_entry",
                at..name.end,
                &[kind, length, value],
            )?,
            name.end,
        ))
    })
}
