#[allow(unused_imports)]
use super::*;

/// For each type in a function signature, how an include binds its record:
/// pinned where it was written, or rebound from the namespace its written
/// name binds in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TypeBindings {
    pub(crate) ret: TypeBinding,
    pub(crate) parameters: Vec<TypeBinding>,
}
