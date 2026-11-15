use crate::sema::EntityId;

/// What a tag an object holds says of the part holding it: the complete
/// object's class, where the part lies in it, and the class whose virtual
/// functions it runs, which is the complete object's, or while a base
/// with virtual bases of its own is made or destroyed, that base's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tag {
    pub(crate) unit: usize,
    pub(crate) complete: EntityId,
    pub(crate) offset: u64,
    pub(crate) behaving: EntityId,
    /// Where `behaving` lies in `complete`.
    pub(crate) behaving_offset: u64,
    /// The complete object's virtual bases, by their types' spellings,
    /// each with its offset from the part.
    pub(crate) virtual_bases: Vec<(String, i128)>,
    /// For the first tag of a base's parts: the first tags of the parts of
    /// the subobjects it makes that have virtual bases, in the order it
    /// makes them.
    pub(crate) subobjects: Vec<u64>,
}
