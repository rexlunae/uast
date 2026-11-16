use crate::bridge::{BridgeDerive, BridgeName, BridgeType, BridgeVariant};
use serde::{Deserialize, Serialize};
use uast_core::Span;

/// An enumeration both sides of a bridge know the variants of. A value
/// of it is an integer, and may be one no variant names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeEnumeration {
    pub name: BridgeName,
    /// The integer it is held as: the one the declaration names
    /// (`repr(u8)`), or the narrowest that holds its variants.
    pub repr: BridgeType,
    pub variants: Vec<BridgeVariant>,
    /// The operations the declaration asks both sides to have for it.
    pub derives: Vec<BridgeDerive>,
    /// The condition it is declared under, as written, when it has one.
    pub condition: Option<String>,
    pub span: Span,
}
