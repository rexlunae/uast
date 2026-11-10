//! MQTT 5's properties (OASIS MQTT 5.0 §2.2.2): a length, then each
//! property's identifier and a value of the type the identifier fixes.

use crate::wire::{bytes, group, number, text};
use crate::{NetError, UnitWriter};
use uast_core::NodeId;

/// A variable byte integer at `at`: its value and where it ends.
pub(super) fn varint(unit: &UnitWriter<'_>, at: usize) -> Result<(u64, usize), NetError> {
    let mut value = 0u64;
    for index in 0..4 {
        let byte = unit.u8(at + index)?;
        value |= u64::from(byte & 0x7F) << (7 * index);
        if byte & 0x80 == 0 {
            return Ok((value, at + index + 1));
        }
    }
    Err(NetError::Malformed(format!(
        "an MQTT variable byte integer at {at} runs past four bytes"
    )))
}

/// A two-byte length and the UTF-8 text after it, as a group named
/// `name`: the node and where it ends.
pub(super) fn string(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    limit: usize,
    utf8: bool,
) -> Result<(NodeId, usize), NetError> {
    let (length_node, length) = number(unit, "length", at, 2)?;
    let start = at + 2;
    let end = start + length as usize;
    if end > limit {
        return Err(NetError::Malformed(format!("an MQTT {name} overruns")));
    }
    let mut children = vec![length_node];
    if length > 0 {
        children.push(if utf8 {
            text(unit, "value", start..end)?
        } else {
            bytes(unit, "value", start..end)?
        });
    }
    Ok((group(unit, name, at..end, &children)?, end))
}

/// The properties at `at`: their node and where they end.
pub(super) fn properties(
    unit: &mut UnitWriter<'_>,
    at: usize,
    limit: usize,
) -> Result<(NodeId, usize), NetError> {
    let (length, start) = varint(unit, at)?;
    let end = start + length as usize;
    if end > limit {
        return Err(NetError::Malformed("MQTT properties overrun".into()));
    }
    let mut children = vec![unit.make_field("property_length", at..start, length)?];
    let mut cursor = start;
    while cursor < end {
        let (id, value) = varint(unit, cursor)?;
        let mut fields = vec![unit.make_field("identifier", cursor..value, id)?];
        let stop = match id {
            1 | 23 | 25 | 36 | 37 | 40 | 41 | 42 => {
                fields.push(number(unit, "value", value, 1)?.0);
                value + 1
            }
            19 | 33 | 34 | 35 => {
                fields.push(number(unit, "value", value, 2)?.0);
                value + 2
            }
            2 | 17 | 24 | 39 => {
                fields.push(number(unit, "value", value, 4)?.0);
                value + 4
            }
            11 => {
                let (number, next) = varint(unit, value)?;
                fields.push(unit.make_field("value", value..next, number)?);
                next
            }
            3 | 8 | 18 | 21 | 26 | 28 | 31 => {
                let (node, next) = string(unit, "value", value, end, true)?;
                fields.push(node);
                next
            }
            9 | 22 => {
                let (node, next) = string(unit, "value", value, end, false)?;
                fields.push(node);
                next
            }
            38 => {
                let (key, next) = string(unit, "key", value, end, true)?;
                let (pair, next) = string(unit, "value", next, end, true)?;
                fields.push(key);
                fields.push(pair);
                next
            }
            _ => return Err(NetError::Malformed(format!("MQTT property {id}"))),
        };
        if stop > end {
            return Err(NetError::Malformed(format!("MQTT property {id} overruns")));
        }
        children.push(group(unit, "property", cursor..stop, &fields)?);
        cursor = stop;
    }
    Ok((group(unit, "properties", at..end, &children)?, end))
}
