use crate::sema::Builtin;

/// A unit-independent description of a C++ type, carried across translation
/// units when re-binding a function template's arguments in its defining unit.
pub(crate) enum LinkedType {
    Builtin(Builtin),
    Qualified {
        inner: Box<LinkedType>,
        constant: bool,
        volatile: bool,
    },
    Pointer(Box<LinkedType>),
    LValueReference(Box<LinkedType>),
    RValueReference(Box<LinkedType>),
    ConstantArray {
        element: Box<LinkedType>,
        size: u64,
    },
    IncompleteArray(Box<LinkedType>),
    /// A class or enumeration named by its qualified path (`a::b::C`).
    Named(Vec<String>),
}
