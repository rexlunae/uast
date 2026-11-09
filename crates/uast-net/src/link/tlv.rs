//! Type–length–value lists, which many link protocols carry.

use crate::address::hex;
use crate::{FieldValue, NetError, UnitWriter};
use std::ops::Range;

/// Writes one option holding a type field, a length field, and the value
/// (as text when `text` says the type is text and it is UTF-8, else hex).
pub(crate) fn option(
    unit: &mut UnitWriter<'_>,
    kind: u16,
    kind_range: Range<usize>,
    length_range: Range<usize>,
    value: Range<usize>,
    text: bool,
) -> Result<(), NetError> {
    let start = kind_range.start.min(length_range.start);
    let mut fields = vec![
        unit.make_field("type", kind_range, kind)?,
        unit.make_field("length", length_range, value.len() as u64)?,
    ];
    if !value.is_empty() {
        let bytes = unit.slice(value.clone())?;
        let shown = match std::str::from_utf8(bytes) {
            Ok(string) if text => FieldValue::Text(string.to_string()),
            _ => FieldValue::Text(hex(bytes)),
        };
        fields.push(unit.make_field("value", value.clone(), shown)?);
    }
    unit.option(kind, start..value.end.max(start + 2), &fields)?;
    Ok(())
}
