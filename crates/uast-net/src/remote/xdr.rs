//! XDR (RFC 4506), which ONC RPC and NFS are written in: big-endian
//! four-byte units, with opaque data and strings padded to a multiple of
//! four.

use crate::wire::{bytes, group, number, text};
use crate::{NetError, UnitWriter};
use uast_core::NodeId;

/// An unsigned 32-bit integer field and its value.
pub(super) fn uint(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
) -> Result<(NodeId, u32), NetError> {
    let (node, value) = number(unit, name, at, 4)?;
    Ok((node, value as u32))
}

/// Variable-length opaque data or a string named `name`, at most `max`
/// bytes, with its length, contents (as text when `string`) and padding,
/// ending by `limit`. Returns the node and where it ends.
pub(super) fn opaque(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    limit: usize,
    string: bool,
) -> Result<(NodeId, usize), NetError> {
    let (length_node, length) = uint(unit, "length", at)?;
    let start = at + 4;
    let length = length as usize;
    let end = start + length;
    let padded = start + length.next_multiple_of(4);
    if padded > limit {
        return Err(NetError::Malformed(format!(
            "XDR data of {length} bytes at {at} overruns {limit}"
        )));
    }
    let mut children = vec![length_node];
    if length > 0 {
        children.push(if string {
            text(unit, "value", start..end)?
        } else {
            bytes(unit, "value", start..end)?
        });
    }
    if padded > end {
        children.push(bytes(unit, "padding", end..padded)?);
    }
    Ok((group(unit, name, at..padded, &children)?, padded))
}
