/// A binary operator of an assembler constant expression. The comparison and
/// logical operators are here too, so that they end an expression rather
/// than being read as two operators; no assembler's `level` gives them one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ConstantOp {
    Shl,
    Shr,
    /// NASM's signed `//`.
    DivSigned,
    /// NASM's signed `%%`.
    RemSigned,
    LogicalOr,
    LogicalAnd,
    Eq,
    Ne,
    Le,
    Ge,
    /// `<>`.
    NotEqual,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Or,
    Xor,
    And,
    /// GNU's `!`: or-not.
    OrNot,
    Lt,
    Gt,
}

impl ConstantOp {
    /// Every operator, a longer spelling before a shorter one it starts with,
    /// so that `<<` is not read as `<`.
    const ALL: [ConstantOp; 22] = [
        ConstantOp::Shl,
        ConstantOp::Shr,
        ConstantOp::DivSigned,
        ConstantOp::RemSigned,
        ConstantOp::LogicalOr,
        ConstantOp::LogicalAnd,
        ConstantOp::Eq,
        ConstantOp::Ne,
        ConstantOp::Le,
        ConstantOp::Ge,
        ConstantOp::NotEqual,
        ConstantOp::Add,
        ConstantOp::Sub,
        ConstantOp::Mul,
        ConstantOp::Div,
        ConstantOp::Rem,
        ConstantOp::Or,
        ConstantOp::Xor,
        ConstantOp::And,
        ConstantOp::OrNot,
        ConstantOp::Lt,
        ConstantOp::Gt,
    ];

    /// The operator `text` starts with, the longest that fits.
    pub(crate) fn scan(text: &[u8]) -> Option<ConstantOp> {
        Self::ALL
            .into_iter()
            .find(|op| text.starts_with(op.as_str().as_bytes()))
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            ConstantOp::Shl => "<<",
            ConstantOp::Shr => ">>",
            ConstantOp::DivSigned => "//",
            ConstantOp::RemSigned => "%%",
            ConstantOp::LogicalOr => "||",
            ConstantOp::LogicalAnd => "&&",
            ConstantOp::Eq => "==",
            ConstantOp::Ne => "!=",
            ConstantOp::Le => "<=",
            ConstantOp::Ge => ">=",
            ConstantOp::NotEqual => "<>",
            ConstantOp::Add => "+",
            ConstantOp::Sub => "-",
            ConstantOp::Mul => "*",
            ConstantOp::Div => "/",
            ConstantOp::Rem => "%",
            ConstantOp::Or => "|",
            ConstantOp::Xor => "^",
            ConstantOp::And => "&",
            ConstantOp::OrNot => "!",
            ConstantOp::Lt => "<",
            ConstantOp::Gt => ">",
        }
    }
}
