use std::ops::Range;

use crate::sema::TypeId;

/// The specifiers and base type parsed at the start of a local declaration.
pub(crate) struct DeclarationSpecifiers {
    /// The resolved base type, or `None` for `auto`.
    pub(crate) base: Option<TypeId>,
    /// The token range of the written type specifiers.
    pub(crate) written: Range<usize>,
    /// Whether `const auto` was written.
    pub(crate) constant_auto: bool,
    /// Whether `constexpr` was written.
    pub(crate) constexpr: bool,
    /// Whether `static` or `thread_local` was written.
    pub(crate) is_static: bool,
}
