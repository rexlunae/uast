//! What the binary readers share: big-endian numbers of any
//! width, length-prefixed vectors, and nodes named for what they hold.

use crate::address::hex;
use crate::{FieldValue, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{NodeId, WireNode};

/// A big-endian unsigned number of `width` bytes (one to eight) at `at`.
pub(crate) fn uint(unit: &UnitWriter<'_>, at: usize, width: usize) -> Result<u64, NetError> {
    let end = at.checked_add(width).ok_or(NetError::Truncated {
        offset: at,
        needed: width,
        available: 0,
    })?;
    Ok(unit
        .slice(at..end)?
        .iter()
        .fold(0, |word, &byte| (word << 8) | u64::from(byte)))
}

/// A number field of `width` bytes at `at`, and its value.
pub(crate) fn number(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    width: usize,
) -> Result<(NodeId, u64), NetError> {
    let value = uint(unit, at, width)?;
    Ok((unit.make_field(name, at..at + width, value)?, value))
}

/// Bytes kept as hexadecimal.
pub(crate) fn bytes(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
) -> Result<NodeId, NetError> {
    let value = hex(unit.slice(range.clone())?);
    unit.make_field(name, range, value)
}

/// Bytes kept as text, read as UTF-8 with anything else replaced.
pub(crate) fn text(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
) -> Result<NodeId, NetError> {
    let value = String::from_utf8_lossy(unit.slice(range.clone())?).into_owned();
    unit.make_field(name, range, value)
}

/// A node named `name` over `range` that holds `children`.
pub(crate) fn group(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    unit.node(
        WireNode::Field,
        range,
        vec![("name", FieldValue::Text(name.to_string()))],
        children,
    )
}

/// A vector whose length takes `width` bytes at `at` and which must end by
/// `limit`: its length field and the range of its contents.
pub(crate) fn vector(
    unit: &mut UnitWriter<'_>,
    at: usize,
    width: usize,
    limit: usize,
) -> Result<(NodeId, Range<usize>), NetError> {
    let (field, length) = number(unit, "length", at, width)?;
    let start = at + width;
    let end = usize::try_from(length)
        .ok()
        .and_then(|length| start.checked_add(length))
        .filter(|&end| end <= limit)
        .ok_or_else(|| {
            NetError::Malformed(format!(
                "a vector of {length} bytes at {at} overruns {limit}"
            ))
        })?;
    Ok((field, start..end))
}

/// A vector of opaque bytes named `name`: its length and, when it holds any,
/// its bytes in hexadecimal. Returns the node and where it ends.
pub(crate) fn opaque(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    width: usize,
    limit: usize,
) -> Result<(NodeId, usize), NetError> {
    let (length, contents) = vector(unit, at, width, limit)?;
    let mut children = vec![length];
    if !contents.is_empty() {
        children.push(bytes(unit, "value", contents.clone())?);
    }
    Ok((
        group(unit, name, at..contents.end, &children)?,
        contents.end,
    ))
}

/// Reads a structure with `read`, and when it refuses, drops what it pushed
/// and keeps the bytes as hexadecimal instead.
pub(crate) fn or_bytes(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
    read: impl FnOnce(&mut UnitWriter<'_>) -> Result<Vec<NodeId>, NetError>,
) -> Result<Vec<NodeId>, NetError> {
    let mark = unit.mark();
    match read(unit) {
        Ok(nodes) => Ok(nodes),
        Err(NetError::Tree(error)) => Err(NetError::Tree(error)),
        Err(_) => {
            unit.rollback(mark);
            if range.is_empty() {
                Ok(Vec::new())
            } else {
                Ok(vec![bytes(unit, name, range)?])
            }
        }
    }
}

/// A list named `name` of `width`-byte numbers each named `item`, after a
/// `length_width`-byte length at `at`, ending by `limit`. Returns the list
/// and where it ends.
pub(crate) fn numbers(
    unit: &mut UnitWriter<'_>,
    name: &str,
    item: &str,
    at: usize,
    length_width: usize,
    width: usize,
    limit: usize,
) -> Result<(NodeId, usize), NetError> {
    let (length, contents) = vector(unit, at, length_width, limit)?;
    if !contents.len().is_multiple_of(width) {
        return Err(NetError::Malformed(format!(
            "{name} holds {} bytes, not a whole number of {width}-byte items",
            contents.len()
        )));
    }
    let mut children = vec![length];
    for start in contents.clone().step_by(width) {
        children.push(number(unit, item, start, width)?.0);
    }
    Ok((
        group(unit, name, at..contents.end, &children)?,
        contents.end,
    ))
}

/// Fails unless a structure read up to `end` fills its `limit` exactly.
pub(crate) fn fills(what: &str, end: usize, limit: usize) -> Result<(), NetError> {
    if end == limit {
        Ok(())
    } else {
        Err(NetError::Malformed(format!(
            "{what} ends at {end}, and its length says {limit}"
        )))
    }
}

/// A field of `value` over `range` that packs the bit fields `subfields`.
pub(crate) fn packed(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
    value: u64,
    subfields: &[NodeId],
) -> Result<NodeId, NetError> {
    unit.node(
        WireNode::Field,
        range,
        vec![
            ("name", FieldValue::Text(name.to_string())),
            ("value", FieldValue::from(value)),
        ],
        subfields,
    )
}

/// Reads one message after another from `at` with `read`, which says where
/// each ends, until the bytes end. A refusal of the first message refuses
/// the unit; after it, the rest is kept as malformed bytes, or as a
/// fragment when the bytes end inside a message.
pub(crate) fn each_message(
    unit: &mut UnitWriter<'_>,
    mut at: usize,
    mut read: impl FnMut(&mut UnitWriter<'_>, usize) -> Result<(NodeId, usize), NetError>,
) -> Result<crate::Handoff, NetError> {
    let opening = at;
    while at < unit.len() {
        let mark = unit.mark();
        match read(unit, at) {
            Ok((message, end)) => {
                unit.message(message);
                at = end;
            }
            Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
            Err(refusal) if at == opening => return Err(refusal),
            Err(refusal) => {
                unit.rollback(mark);
                let reason = if matches!(refusal, NetError::Truncated { .. }) {
                    crate::PayloadReason::Fragment
                } else {
                    crate::PayloadReason::Malformed
                };
                return Ok(crate::Handoff::opaque(at..unit.len(), reason));
            }
        }
    }
    Ok(crate::Handoff::none())
}
