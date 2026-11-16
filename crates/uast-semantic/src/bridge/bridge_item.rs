use crate::bridge::{BridgeEnumeration, BridgeFunction, BridgeName, BridgeOpaque, BridgeRecord};
use serde::{Deserialize, Serialize};

/// One thing a bridge declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BridgeItem {
    /// A record both sides know the fields of.
    Record(BridgeRecord),
    /// An enumeration both sides know the variants of.
    Enumeration(BridgeEnumeration),
    /// A type one side defines and the other only passes around.
    Opaque(BridgeOpaque),
    /// A function one side defines and the other calls.
    Function(BridgeFunction),
}

impl BridgeItem {
    /// The item's names on both sides.
    pub fn name(&self) -> &BridgeName {
        match self {
            BridgeItem::Record(record) => &record.name,
            BridgeItem::Enumeration(enumeration) => &enumeration.name,
            BridgeItem::Opaque(opaque) => &opaque.name,
            BridgeItem::Function(function) => &function.name,
        }
    }
}
