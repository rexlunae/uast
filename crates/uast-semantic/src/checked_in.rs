use crate::TypeId;

/// What [the checker](crate::Program::check) was reading where it found
/// a fault, so that what made the program fail can be told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum CheckedIn {
    /// The definition of this type.
    Type(TypeId),
    /// An implementation of this interface.
    Implementation(TypeId),
    /// The function at this place among the program's, its signature or
    /// its body.
    Function(usize),
    /// The top-level body.
    Body,
    /// Anything else: a declaration, a global, a member or a name the
    /// program has twice.
    Elsewhere,
}
