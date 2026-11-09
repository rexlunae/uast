//! QPACK field sections (RFC 9204 §4.5), as HTTP/3's HEADERS and
//! PUSH_PROMISE frames carry them.
//!
//! A section opens with the required insert count and the base, then field
//! lines. A line that refers to the static table states the header it
//! carries; one that refers to the dynamic table, which the encoder stream
//! fills, keeps its index, since this reads one stream at a time.

use super::literal::{line, number, string};
use super::tables::QPACK_STATIC;
use crate::internet::bits;
use crate::wire::packed;
use crate::{NetError, UnitWriter};
use std::ops::Range;
use uast_core::NodeId;

/// The field section in `range`: its prefix and its lines.
pub(super) fn field_section(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let (count, _, at) = number(unit, "required_insert_count", range.start, 8, range.end)?;
    let sign = unit.u8(at)? >> 7;
    let flag = unit.make_bit_field("sign", at..at + 1, bits(0, 1), sign)?;
    let (delta, end) = super::codes::prefixed(unit, at, 7, range.end)?;
    let base = packed(unit, "delta_base", at..end, delta, &[flag])?;
    let mut nodes = vec![count, base];
    let mut at = end;
    while at < range.end {
        let first = unit.u8(at)?;
        let (node, end) = if first & 0x80 != 0 {
            let fixed = first & 0x40 != 0;
            let (index, value, end) = number(unit, "index", at, 6, range.end)?;
            let header = fixed.then(|| entry(value)).transpose()?;
            (
                line(unit, "indexed", at..end, header.as_ref(), &[index])?,
                end,
            )
        } else if first & 0xC0 == 0x40 {
            let fixed = first & 0x10 != 0;
            let (index, value, next) = number(unit, "name_index", at, 4, range.end)?;
            let (literal, text, end) = string(unit, "value", next, 7, range.end)?;
            let header = fixed
                .then(|| entry(value))
                .transpose()?
                .map(|(name, _)| (name, text));
            let node = line(
                unit,
                "literal_with_name_reference",
                at..end,
                header.as_ref(),
                &[index, literal],
            )?;
            (node, end)
        } else if first & 0xE0 == 0x20 {
            let (name, name_text, next) = string(unit, "name", at, 3, range.end)?;
            let (value, value_text, end) = string(unit, "value", next, 7, range.end)?;
            let header = (name_text, value_text);
            let node = line(
                unit,
                "literal_with_literal_name",
                at..end,
                Some(&header),
                &[name, value],
            )?;
            (node, end)
        } else if first & 0xF0 == 0x10 {
            let (index, _, end) = number(unit, "post_base_index", at, 4, range.end)?;
            (
                line(unit, "indexed_post_base", at..end, None, &[index])?,
                end,
            )
        } else {
            let (index, _, next) = number(unit, "post_base_name_index", at, 3, range.end)?;
            let (literal, _, end) = string(unit, "value", next, 7, range.end)?;
            let node = line(
                unit,
                "literal_with_post_base_name_reference",
                at..end,
                None,
                &[index, literal],
            )?;
            (node, end)
        };
        nodes.push(node);
        at = end;
    }
    Ok(nodes)
}

/// The static table's entry at `index`.
fn entry(index: u64) -> Result<(String, String), NetError> {
    QPACK_STATIC
        .get(index as usize)
        .map(|&(name, value)| (name.to_string(), value.to_string()))
        .ok_or_else(|| NetError::Malformed(format!("QPACK static index {index}")))
}
