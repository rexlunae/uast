use crate::sema::TypeId;

/// What a function returns, and how.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Returns {
    /// Nothing: `void`, a constructor or destructor.
    Nothing,
    /// A scalar of a type.
    Value(TypeId),
    /// A reference to an object of a type, as its address.
    Reference(TypeId),
    /// A class object, built at the address the caller passes.
    Object(TypeId),
    /// An `auto` result not yet deduced: lowering the body stops at the
    /// first `return`, whose operand deduces it.
    Deduce,
}
