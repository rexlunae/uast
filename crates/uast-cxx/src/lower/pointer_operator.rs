/// One of a declarator's pointer operators or the qualifiers after one,
/// in the order written: `* const *` is `Pointer, Const, Pointer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointerOperator {
    Pointer,
    Const,
    Volatile,
}
