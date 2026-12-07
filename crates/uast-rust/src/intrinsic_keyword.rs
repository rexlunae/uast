//! The keyword arguments the lowering adds to a call for the runtime,
//! beside the ones the program writes.

use std::fmt;

/// A keyword argument only the lowering passes. Its name begins with `$`,
/// so no argument the program names can be it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum IntrinsicKeyword {
    /// The type a result is wanted as, as written: `$type`.
    Type,
    /// The class of the program's own type a result is to be: `$class`.
    Class,
    /// The name that type was declared under: `$named`.
    Named,
    /// Where a `#[track_caller]` function was called from: `$caller`,
    /// also the name of the parameter that receives it.
    Caller,
}

impl IntrinsicKeyword {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Type => "$type",
            Self::Class => "$class",
            Self::Named => "$named",
            Self::Caller => "$caller",
        }
    }
}

impl fmt::Display for IntrinsicKeyword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
