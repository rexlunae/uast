use crate::ValueType;

/// What a function of the program lends: each of its `Return`s gives a
/// part of what its parameter at `index` reaches, a `target` held there
/// (an element of a run a field of it owns, as `operator[]` of a
/// `std::vector` gives). The call's argument there lends it to the
/// variable the call is bound to, for as long as that is used, as a Rust
/// function that takes one reference and returns one does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lending {
    pub(crate) index: usize,
    pub(crate) target: ValueType,
}
