use crate::bridge::{BridgeDerive, BridgeField, BridgeName};
use serde::{Deserialize, Serialize};
use uast_core::Span;

/// A record both sides of a bridge know the fields of, laid out the same
/// on both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeRecord {
    pub name: BridgeName,
    pub fields: Vec<BridgeField>,
    /// Explicit alignment requested by `repr(align(N))`.
    pub alignment: Option<u64>,
    /// The operations the declaration asks both sides to have for it
    /// (`derive(Clone, PartialEq)`), by name, as written.
    pub derives: Vec<BridgeDerive>,
    /// The condition it is declared under, as written, when it has one.
    pub condition: Option<String>,
    pub span: Span,
}
