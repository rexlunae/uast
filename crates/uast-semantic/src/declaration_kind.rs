use serde::{Deserialize, Serialize};

/// What a [`Declaration`](crate::Declaration) names: something the program
/// uses but that is defined outside it, by the system it runs on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeclarationKind {
    /// A function, called with exactly its parameters.
    #[default]
    Function,
    /// A function that takes more arguments after its parameters, as C's
    /// `...` does: each passed as its own type.
    VariadicFunction,
    /// A named constant, such as a C header's `O_RDONLY`, kept by name: its
    /// value is the system's, read as the declaration's `return_type`. It
    /// has no parameters.
    Constant,
}

impl DeclarationKind {
    /// Whether it is called rather than read.
    pub fn is_function(self) -> bool {
        !matches!(self, Self::Constant)
    }
}
