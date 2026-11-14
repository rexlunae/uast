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
    /// What the function returns, once a call reads its value: a pointer
    /// where a use takes the value as one, else `int`, as C takes an
    /// undeclared function to return, whatever integer a use converts it
    /// to. `None` while every call discards its value.
    pub(crate) ret: Option<CType>,
    /// Whether uses took its result as pointers to different things, so
    /// it is `void *` from then on.
    pub(crate) mixed: bool,
    /// Where it was first called: file index and span.
    pub(crate) at: (usize, Span),
}
