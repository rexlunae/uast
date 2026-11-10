//! The pieces HPACK and QPACK field lines are written in.

use super::codes::{huffman, prefixed};
use crate::internet::bits;
use crate::wire::{group, packed};
use crate::{FieldValue, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{NodeId, WireNode};

/// A string literal named `name` at `at`: a Huffman flag just above a
/// `prefix`-bit length, then that many bytes, Huffman-coded or not. Returns
/// its node, the text it holds and where it ends.
pub(super) fn string(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    prefix: u32,
    limit: usize,
) -> Result<(NodeId, String, usize), NetError> {
    let coded = unit.u8(at)? & (1 << prefix) != 0;
    let (length, start) = prefixed(unit, at, prefix, limit)?;
    let end = usize::try_from(length)
        .ok()
        .and_then(|length| start.checked_add(length))
        .filter(|&end| end <= limit)
        .ok_or_else(|| {
            NetError::Malformed(format!("a string of {length} bytes at {at} overruns"))
        })?;
    let raw = unit.slice(start..end)?;
    let text = if coded {
        huffman(raw)?
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };
    let flag = unit.make_bit_field("huffman", at..at + 1, bits(7 - prefix, 1), coded)?;
    let length = packed(unit, "length", at..start, length, &[flag])?;
    Ok((group(unit, name, at..end, &[length])?, text, end))
}

/// A prefixed integer named `name` at `at`, as a field.
pub(super) fn number(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    prefix: u32,
    limit: usize,
) -> Result<(NodeId, u64, usize), NetError> {
    let (value, end) = prefixed(unit, at, prefix, limit)?;
    Ok((unit.make_field(name, at..end, value)?, value, end))
}

/// A field line named `kind` over `range` holding `children`, stating the
/// header it carries when that is known.
pub(super) fn line(
    unit: &mut UnitWriter<'_>,
    kind: &str,
    range: Range<usize>,
    header: Option<&(String, String)>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    let mut facts = vec![("name", FieldValue::Text(kind.to_string()))];
    if let Some((name, value)) = header {
        facts.push(("header_name", FieldValue::Text(name.clone())));
        facts.push(("header_value", FieldValue::Text(value.clone())));
    }
    unit.node(WireNode::Field, range, facts, children)
}
