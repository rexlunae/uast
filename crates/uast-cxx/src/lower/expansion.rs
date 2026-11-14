use crate::sema::EntityId;

/// A pack expansion's packs: how many elements each has, the template
/// parameter packs its pattern names, and the function parameter packs
/// (by their place among the function's).
pub(crate) struct Expansion {
    pub(crate) length: usize,
    pub(crate) templates: Vec<(EntityId, usize)>,
    pub(crate) functions: Vec<usize>,
}
