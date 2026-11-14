#[allow(unused_imports)]
use super::*;

/// A function the input calls but declares nowhere, as its calls use it
/// (`Unit::externs_from_use`): it comes from a header the input does not
/// have, and is called through `extern "C"` with the signature its uses
/// give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExternUse {
    /// The arguments every call passes, as promoted: the wider of two
    /// integers, a pointer for a pointer or array.
    pub(crate) parameters: Vec<CType>,
    /// Whether calls pass different numbers of arguments: those after
    /// `parameters` are passed as their own types, as to C's `...`.
    pub(crate) variadic: bool,
    /// What a call's value is used as, once one is: the type of the
    /// variable it initializes or is assigned to, of the return it is,
    /// the parameter it is passed for, or the type it is cast to; `int`,
    /// as C once took an undeclared function to return, where nothing
    /// says. `None` while every call discards its value.
    pub(crate) ret: Option<CType>,
    /// Where it was first called: file index and span.
    pub(crate) at: (usize, Span),
}
