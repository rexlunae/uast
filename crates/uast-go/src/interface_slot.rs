use uast_semantic::{TypeId, ValueType};

/// The type id and receiver reference type of one Go interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceSlot {
    pub id: TypeId,
    pub receiver: ValueType,
}
