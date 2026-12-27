use std::collections::HashMap;
use uast_semantic::TypeId;

/// The items of a multi-crate workspace that live in another crate, by the
/// crate identifier each is reached through.
///
/// Lowering one crate emits only its own functions, types and globals, and
/// refers to the others as `crate_name::item`. The workspace linker builds
/// one of these for each member crate.
#[derive(Debug, Clone, Default)]
pub struct ExternalCrates {
    /// Function name to the crate identifier that defines it.
    pub functions: HashMap<String, String>,
    /// Type id to the crate identifier that defines it.
    pub types: HashMap<TypeId, String>,
    /// Global name to the crate identifier that defines it.
    pub globals: HashMap<String, String>,
}
