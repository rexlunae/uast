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
    pub(crate) fn level(self, operator: &str) -> Option<u8> {
        Some(match (self, operator) {
            (Self::Gnu, "+" | "-") => 1,
            (Self::Gnu, "|" | "^" | "&" | "!") => 2,
            (Self::Gnu, "*" | "/" | "%" | "<<" | ">>") => 3,
            (Self::Nasm, "|") => 1,
            (Self::Nasm, "^") => 2,
            (Self::Nasm, "&") => 3,
            (Self::Nasm, "<<" | ">>") => 4,
            (Self::Nasm, "+" | "-") => 5,
            (Self::Nasm, "*" | "/" | "%" | "//" | "%%") => 6,
            (Self::Masm, "+" | "-") => 1,
            (Self::Masm, "*") => 2,
            _ => return None,
        })
    }
}
