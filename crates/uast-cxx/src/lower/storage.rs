/// How a local variable or parameter is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Storage {
    /// Its binding holds its scalar value.
    Value,
    /// Its binding holds the bytes of a class object or array, whose
    /// address is the object's.
    Object,
    /// Its binding holds the address of the object: a reference, or a class
    /// parameter passed by value, which the caller copied.
    Indirect,
    /// It is a global: a static local.
    Global,
}
