use std::fmt;

use serde::{Deserialize, Serialize};

/// The operator of a binary operator `Group` (spec 0001 §5.2: `role` =
/// `binop:OP`). The vocabulary is the Python seed's binary, boolean and
/// comparison operators, spelled as Python spells them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BinaryOperator {
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `//`, rounding toward negative infinity.
    FloorDivide,
    /// `%`, with the sign of the divisor.
    Modulo,
    /// `**`
    Power,
    /// `@`
    MatrixMultiply,
    /// `<<`
    ShiftLeft,
    /// `>>`
    ShiftRight,
    /// `&`
    BitAnd,
    /// `|`
    BitOr,
    /// `^`
    BitXor,
    /// `and` (also read from `&&`)
    And,
    /// `or` (also read from `||`)
    Or,
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    LessEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterEqual,
    /// `in`
    In,
    /// `not in`
    NotIn,
    /// `is`
    Is,
    /// `is not`
    IsNot,
}

impl BinaryOperator {
    /// Every operator.
    pub const ALL: [Self; 25] = [
        Self::Add,
        Self::Subtract,
        Self::Multiply,
        Self::Divide,
        Self::FloorDivide,
        Self::Modulo,
        Self::Power,
        Self::MatrixMultiply,
        Self::ShiftLeft,
        Self::ShiftRight,
        Self::BitAnd,
        Self::BitOr,
        Self::BitXor,
        Self::And,
        Self::Or,
        Self::Equal,
        Self::NotEqual,
        Self::Less,
        Self::LessEqual,
        Self::Greater,
        Self::GreaterEqual,
        Self::In,
        Self::NotIn,
        Self::Is,
        Self::IsNot,
    ];

    /// The operator's canonical spelling, as it follows `binop:`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::FloorDivide => "//",
            Self::Modulo => "%",
            Self::Power => "**",
            Self::MatrixMultiply => "@",
            Self::ShiftLeft => "<<",
            Self::ShiftRight => ">>",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::And => "and",
            Self::Or => "or",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
            Self::In => "in",
            Self::NotIn => "not in",
            Self::Is => "is",
            Self::IsNot => "is not",
        }
    }

    /// Parses an operator spelling: the canonical one, or `&&` and `||` for
    /// `and` and `or`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "&&" => Some(Self::And),
            "||" => Some(Self::Or),
            _ => Self::ALL.into_iter().find(|op| op.as_str() == s),
        }
    }
}

impl fmt::Display for BinaryOperator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::BinaryOperator;

    #[test]
    fn spellings_round_trip() {
        for op in BinaryOperator::ALL {
            assert_eq!(BinaryOperator::parse(op.as_str()), Some(op), "{op}");
        }
        assert_eq!(BinaryOperator::parse("&&"), Some(BinaryOperator::And));
        assert_eq!(BinaryOperator::parse("||"), Some(BinaryOperator::Or));
        assert_eq!(BinaryOperator::parse("<>"), None);
    }
}
