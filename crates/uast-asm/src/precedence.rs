use crate::constant_op::ConstantOp;

/// How tightly the binary operators of a constant expression bind, which differs
/// between assemblers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precedence {
    /// GNU `as` and LLVM's assembler: `* / % << >>` bind tightest, then `| ^ & !`
    /// (the last is or-not), then `+ -`. `/` and `%` are signed.
    Gnu,
    /// NASM, as C does: `* / % // %%`, then `+ -`, then `<< >>`, then `&`, `^` and
    /// `|`. `/` and `%` are unsigned, `//` and `%%` signed.
    Nasm,
    /// MASM: `*` binds tighter than `+ -`. MASM writes its other operators as words
    /// (`SHL`, `AND`, `MOD`), and its `/` is left unevaluated, so an expression using
    /// them stays as written.
    Masm,
}

impl Precedence {
    /// How tightly `operator` binds, higher binding tighter, or `None` when this
    /// assembler has no such binary operator.
    pub(crate) fn level(self, operator: ConstantOp) -> Option<u8> {
        use ConstantOp::*;
        Some(match (self, operator) {
            (Self::Gnu, Add | Sub) => 1,
            (Self::Gnu, Or | Xor | And | OrNot) => 2,
            (Self::Gnu, Mul | Div | Rem | Shl | Shr) => 3,
            (Self::Nasm, Or) => 1,
            (Self::Nasm, Xor) => 2,
            (Self::Nasm, And) => 3,
            (Self::Nasm, Shl | Shr) => 4,
            (Self::Nasm, Add | Sub) => 5,
            (Self::Nasm, Mul | Div | Rem | DivSigned | RemSigned) => 6,
            (Self::Masm, Add | Sub) => 1,
            (Self::Masm, Mul) => 2,
            _ => return None,
        })
    }
}
