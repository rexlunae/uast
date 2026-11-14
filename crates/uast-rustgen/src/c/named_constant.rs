#[allow(unused_imports)]
use super::*;

/// One value a kept constant has in the program ([`CConstant`]): the units
/// that define the macro alike share it, and one whose definition differs
/// has its own.
#[derive(Debug, Clone)]
pub(crate) struct NamedConstant {
    /// The macro's value, as the units define it.
    pub(crate) value: String,
    /// The program's name for it: the macro's, or, for a second value of
    /// the same macro, the macro's with `_2`, `_3` and so on.
    pub(crate) name: String,
    pub(crate) ty: CType,
}
