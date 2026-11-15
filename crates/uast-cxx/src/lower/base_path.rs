use crate::sema::EntityId;

/// How a base class's subobject is reached from an object of a class
/// derived from it: `offset` bytes past the object, or past the virtual
/// base `virtual_base` it is in, which the object's tag locates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BasePath {
    pub(crate) virtual_base: Option<EntityId>,
    pub(crate) offset: u64,
}
