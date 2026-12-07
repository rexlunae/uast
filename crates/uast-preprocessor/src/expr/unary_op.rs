/// A unary operator of a `#if` expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum UnaryOp {
    Plus,
    Minus,
    BitNot,
    LogicalNot,
}

impl UnaryOp {
    /// The operator a punctuator spells, if it is a unary one.
    pub(super) fn from_punct(text: &str) -> Option<UnaryOp> {
        Some(match text {
            "+" => UnaryOp::Plus,
            "-" => UnaryOp::Minus,
            "~" => UnaryOp::BitNot,
            "!" => UnaryOp::LogicalNot,
            _ => return None,
        })
    }
}
