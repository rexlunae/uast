use std::collections::HashMap;

/// Which lowered unit each item of a merged program came from, by merged name
/// or type index.
#[derive(Debug, Default)]
pub(crate) struct UnitOwnership {
    /// Merged function name to the unit that defined it.
    pub functions: HashMap<String, usize>,
    /// Merged global name to the unit that defined it.
    pub globals: HashMap<String, usize>,
    /// Merged type id (its index in `Program::types`) to the unit that first
    /// defined it, `None` for a structural type added after merging.
    pub types: Vec<Option<usize>>,
    /// Unit index of each top-level body statement.
    pub body: Vec<usize>,
    /// Each unit's entry point, by its merged function name.
    pub entries: Vec<Option<String>>,
}
