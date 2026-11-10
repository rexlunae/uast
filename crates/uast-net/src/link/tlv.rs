//! Type–length–value lists, which many link protocols carry.

use crate::address::hex;
use crate::{FieldValue, NetError, UnitWriter};
use std::ops::Range;
use uast_core::NodeId;

/// Writes one option of kind `kind` spanning `range`: its `header` fields
/// (the type and length, as the protocol lays them out), then the value
/// (as text when `text` says the type is text and it is UTF-8, else hex).
pub(crate) fn option(
    unit: &mut UnitWriter<'_>,
    kind: u16,
    range: Range<usize>,
    mut header: Vec<NodeId>,
    value: Range<usize>,
    text: bool,
) -> Result<(), NetError> {
    if !value.is_empty() {
        let bytes = unit.slice(value.clone())?;
        let shown = match std::str::from_utf8(bytes) {
            Ok(string) if text => FieldValue::Text(string.to_string()),
            _ => FieldValue::Text(hex(bytes)),
        };
        header.push(unit.make_field("value", value, shown)?);
    }
    unit.option(kind, range, &header)?;
    Ok(())
}
