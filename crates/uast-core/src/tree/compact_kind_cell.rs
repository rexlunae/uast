use serde::{Deserialize, Serialize};

use super::compact_value::CompactValue;

/// One cell of a kind row in a [`CompactTree`](super::CompactTree)'s JSON:
/// the row's first cell is its node type, by core name or as
/// `[dialect, type_id]`; each later cell is the value in one attribute
/// column, `null` where the kind lacks that attribute.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum CompactKindCell {
    Absent(()),
    Value(CompactValue),
    Type(u16, u8),
}
