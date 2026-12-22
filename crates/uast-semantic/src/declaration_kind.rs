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
    /// A function lifted machine code calls through the machine's own
    /// convention, not C's: the simulated stack pointer, then every
    /// argument register, with the result in the result register. A native
    /// call to it needs an adapter that passes what those registers hold
    /// as the function's real parameters.
    MachineFunction,
    /// A named constant, such as a C header's `O_RDONLY`, kept by name: its
    /// value is the system's, read as the declaration's `return_type`. It
    /// has no parameters.
    Constant,
    /// An external mutable global variable defined outside the program
    /// (`extern int errno;` / `extern "C" { static mut ... }`).
    MutableGlobal,
}

impl DeclarationKind {
    /// Whether it is called rather than read.
    pub fn is_function(self) -> bool {
        !matches!(self, Self::Constant | Self::MutableGlobal)
    }
}
