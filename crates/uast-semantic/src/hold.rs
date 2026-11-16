use serde::{Deserialize, Serialize};

/// How a [`Reference`](crate::ValueType::Reference) holds the value an
/// [`Access`](crate::TypeDefinition::Access) reaches: who else may reach
/// that value while the reference is in use, and who ends its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Hold {
    /// The value belongs to someone else, who keeps it alive for as long as
    /// the reference is used. While a `mutable` borrow is in use nothing else
    /// reads or writes the value; while one that is not `mutable` is in use
    /// nothing writes it, through this reference or any other way.
    Borrowed { mutable: bool },
    /// The value belongs to the reference and to nothing else: it comes
    /// into being where an [`Own`](crate::ExpressionKind::Own) makes it and
    /// its life ends when the variable holding the reference goes out of
    /// scope. The reference is not copied; what it reaches is lent out by
    /// a [`Borrow`](crate::ExpressionKind::Borrow). This is the intent of a
    /// pointer in C, C++ or Pascal that holds what one allocation returned
    /// until it is released, of C++'s `unique_ptr`, and of Rust's `Box`.
    Owned,
}

impl Hold {
    /// Whether the value may be written through the reference.
    pub fn writes(self) -> bool {
        match self {
            Hold::Borrowed { mutable } => mutable,
            Hold::Owned => true,
        }
    }
}
