use super::{Declaration, FunctionType, Name, Qualifiers, Tokens};
use std::rc::Rc;

/// A type as written.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeName {
    /// Built-in: the keywords, as written (`unsigned long long`).
    Builtin(Vec<Rc<str>>),
    Named(Name),
    /// `struct S`, `enum class E`, `typename T::type`.
    Elaborated(Rc<str>, Name),
    Decltype(Tokens),
    /// `auto` or `decltype(auto)`.
    Auto,
    /// A type the declaration defines in place: `struct { int a; } x;`.
    Defined(Box<Declaration>),
    Qualified(Qualifiers, Box<TypeName>),
    Pointer(Box<TypeName>),
    LvalueReference(Box<TypeName>),
    RvalueReference(Box<TypeName>),
    MemberPointer(Name, Box<TypeName>),
    Array(Box<TypeName>, Option<Tokens>),
    Function(Box<FunctionType>),
    /// `T...` in a parameter.
    Pack(Box<TypeName>),
    /// A compiler built-in that maps types (`__remove_reference_t(T)`,
    /// `__underlying_type(T)`): its name and arguments.
    Transform(Rc<str>, Tokens),
    /// A type already worked out, which nothing wrote: a lambda's
    /// closure's member holding a capture.
    Resolved(crate::sema::TypeId),
}
