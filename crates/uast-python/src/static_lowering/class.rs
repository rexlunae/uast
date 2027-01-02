use uast_core::NodeId;
use uast_semantic::TypeId;

/// A statically typed Python class: an object type and the definition it came
/// from.
pub(crate) struct Class {
    pub(crate) name: String,
    pub(crate) type_id: TypeId,
    pub(crate) node: NodeId,
}
