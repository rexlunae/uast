use std::fmt;

use super::{BinaryOperator, Operator};

/// An assignment operator: `=`, or a compound one that applies a binary
/// operator to the object and the right operand first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssignOperator {
    Assign,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    BitAnd,
    BitXor,
    BitOr,
}

impl AssignOperator {
    /// The token it is written as.
    pub const fn operator(self) -> Operator {
        match self {
            Self::Assign => Operator::Assign,
            Self::Add => Operator::PlusAssign,
            Self::Sub => Operator::MinusAssign,
            Self::Mul => Operator::StarAssign,
            Self::Div => Operator::SlashAssign,
            Self::Rem => Operator::PercentAssign,
            Self::Shl => Operator::LessLessAssign,
            Self::Shr => Operator::GreaterGreaterAssign,
            Self::BitAnd => Operator::AmpAssign,
            Self::BitXor => Operator::CaretAssign,
            Self::BitOr => Operator::PipeAssign,
        }
    }

    /// The assignment a token is, if it is one.
    pub fn from_operator(op: Operator) -> Option<Self> {
        Some(match op {
            Operator::Assign => Self::Assign,
            Operator::PlusAssign => Self::Add,
            Operator::MinusAssign => Self::Sub,
            Operator::StarAssign => Self::Mul,
            Operator::SlashAssign => Self::Div,
            Operator::PercentAssign => Self::Rem,
            Operator::LessLessAssign => Self::Shl,
            Operator::GreaterGreaterAssign => Self::Shr,
            Operator::AmpAssign => Self::BitAnd,
            Operator::CaretAssign => Self::BitXor,
            Operator::PipeAssign => Self::BitOr,
            _ => return None,
        })
    }

    /// The assignment a token's text is, if it is one.
    pub fn from_token(token: &str) -> Option<Self> {
        Operator::from_token(token).and_then(Self::from_operator)
    }

    /// The binary operator a compound assignment applies: `Add` for
    /// `+=`. Plain `=` applies none.
    pub const fn binary(self) -> Option<BinaryOperator> {
        Some(match self {
            Self::Assign => return None,
            Self::Add => BinaryOperator::Add,
            Self::Sub => BinaryOperator::Sub,
            Self::Mul => BinaryOperator::Mul,
            Self::Div => BinaryOperator::Div,
            Self::Rem => BinaryOperator::Rem,
            Self::Shl => BinaryOperator::Shl,
            Self::Shr => BinaryOperator::Shr,
            Self::BitAnd => BinaryOperator::BitAnd,
            Self::BitXor => BinaryOperator::BitXor,
            Self::BitOr => BinaryOperator::BitOr,
        })
    }

    /// The token it is written as: `=`, `<<=`.
    pub const fn token(self) -> &'static str {
        self.operator().token()
    }

    /// The name of the function that overloads it: `operator+=`.
    pub const fn function_name(self) -> &'static str {
        self.operator().function_name()
    }
}

impl fmt::Display for AssignOperator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.token())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compound_assignment_is_its_binary_operator_then_equals() {
        for op in Operator::ALL {
            if let Some(a) = op.assignment() {
                assert_eq!(a.operator(), *op);
                let expected = match a.binary() {
                    Some(b) => format!("{}=", b.token()),
                    None => "=".to_string(),
                };
                assert_eq!(a.token(), expected);
            }
        }
    }
}
