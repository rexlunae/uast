use crate::TypeId;
use std::collections::{HashMap, HashSet};

/// What is read of a program once to make constructors of its
/// initializers.
pub(crate) struct Filling {
    /// Where each function is among the program's, the first of a name.
    pub(crate) named: HashMap<String, usize>,
    /// The records with a finalizer.
    pub(crate) finalized: HashSet<TypeId>,
    /// The names of each record's members.
    pub(crate) members: HashMap<TypeId, HashSet<String>>,
    /// Every name the program gives a function, declaration, global,
    /// parameter or variable: what a function made is not named.
    pub(crate) taken: HashSet<String>,
}
