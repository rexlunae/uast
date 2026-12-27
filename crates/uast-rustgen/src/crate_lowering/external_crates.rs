use std::collections::{BTreeSet, HashMap, HashSet};
use uast_semantic::{TypeId, ValueType};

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
    /// Crate identifiers this crate's Cargo dependencies include.
    pub dependencies: HashSet<String>,
    /// The crate identifier being lowered, when it is a workspace member.
    pub crate_name: Option<String>,
    /// The implicit exception payload types each crate's `__UastException`
    /// enum can carry, by crate identifier.
    pub exception_types: HashMap<String, Vec<ValueType>>,
    /// The foreign crates each crate's `__UastException` nests, by crate
    /// identifier.
    pub exception_children: HashMap<String, BTreeSet<String>>,
}
