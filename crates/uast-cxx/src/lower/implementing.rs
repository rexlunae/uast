use crate::sema::EntityId;

/// A class kept as a record that implements an interface.
pub(crate) struct Implementing {
    pub(crate) unit: usize,
    pub(crate) definition: EntityId,
    pub(crate) record: uast_semantic::TypeId,
    pub(crate) interface: uast_semantic::TypeId,
    /// The record's first field, where the class's layout keeps its tag.
    pub(crate) field: String,
}
