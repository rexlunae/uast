use std::fmt;

use super::Operator;

/// An operator between two operands of a binary expression, from
/// pointer-to-member access down to `||`. The comma and the assignments,
/// which group differently, are not among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
    /// `.*`
    PtrMemDot,
    /// `->*`
    PtrMemArrow,
    Mul,
    Div,
    Rem,
    Add,
    Sub,
    Shl,
    Shr,
    /// `<=>`
    ThreeWay,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    BitAnd,
    BitXor,
    BitOr,
    LogicalAnd,
    LogicalOr,
}

impl BinaryOperator {
    /// The token it is written as.
    pub const fn operator(self) -> Operator {
        match self {
            Self::PtrMemDot => Operator::DotStar,
            Self::PtrMemArrow => Operator::ArrowStar,
            Self::Mul => Operator::Star,
            Self::Div => Operator::Slash,
            Self::Rem => Operator::Percent,
            Self::Add => Operator::Plus,
            Self::Sub => Operator::Minus,
            Self::Shl => Operator::LessLess,
            Self::Shr => Operator::GreaterGreater,
            Self::ThreeWay => Operator::Spaceship,
            Self::Lt => Operator::Less,
            Self::Le => Operator::LessEqual,
            Self::Gt => Operator::Greater,
            Self::Ge => Operator::GreaterEqual,
            Self::Eq => Operator::EqualEqual,
            Self::Ne => Operator::ExclaimEqual,
            Self::BitAnd => Operator::Amp,
            Self::BitXor => Operator::Caret,
            Self::BitOr => Operator::Pipe,
            Self::LogicalAnd => Operator::AmpAmp,
            Self::LogicalOr => Operator::PipePipe,
        }
    }

    /// The binary operator a token is, if it is one.
    pub fn from_operator(op: Operator) -> Option<Self> {
        Some(match op {
            Operator::DotStar => Self::PtrMemDot,
            Operator::ArrowStar => Self::PtrMemArrow,
            Operator::Star => Self::Mul,
            Operator::Slash => Self::Div,
            Operator::Percent => Self::Rem,
            Operator::Plus => Self::Add,
            Operator::Minus => Self::Sub,
            Operator::LessLess => Self::Shl,
            Operator::GreaterGreater => Self::Shr,
            Operator::Spaceship => Self::ThreeWay,
            Operator::Less => Self::Lt,
            Operator::LessEqual => Self::Le,
            Operator::Greater => Self::Gt,
            Operator::GreaterEqual => Self::Ge,
            Operator::EqualEqual => Self::Eq,
            Operator::ExclaimEqual => Self::Ne,
            Operator::Amp => Self::BitAnd,
            Operator::Caret => Self::BitXor,
            Operator::Pipe => Self::BitOr,
            Operator::AmpAmp => Self::LogicalAnd,
            Operator::PipePipe => Self::LogicalOr,
            _ => return None,
        })
    }

    /// The binary operator a token's text is, if it is one.
    pub fn from_token(token: &str) -> Option<Self> {
        Operator::from_token(token).and_then(Self::from_operator)
    }

    /// The token it is written as: `+`, `<=>`.
    pub const fn token(self) -> &'static str {
        self.operator().token()
    }

    /// The name of the function that overloads it: `operator+`.
    pub const fn function_name(self) -> &'static str {
        self.operator().function_name()
    }

    /// How tightly it binds, higher binding tighter, as the grammar of
    /// [expr.mptr.oper] through [expr.log.or] nests them: every operator
    /// here groups left to right.
    pub const fn precedence(self) -> u8 {
        match self {
            Self::PtrMemDot | Self::PtrMemArrow => 12,
            Self::Mul | Self::Div | Self::Rem => 11,
            Self::Add | Self::Sub => 10,
            Self::Shl | Self::Shr => 9,
            Self::ThreeWay => 8,
            Self::Lt | Self::Le | Self::Gt | Self::Ge => 7,
            Self::Eq | Self::Ne => 6,
            Self::BitAnd => 5,
            Self::BitXor => 4,
            Self::BitOr => 3,
            Self::LogicalAnd => 2,
            Self::LogicalOr => 1,
        }
    }

    /// `&&` or `||`, whose right operand is read only when the left does
    /// not decide.
    pub const fn is_logical(self) -> bool {
        matches!(self, Self::LogicalAnd | Self::LogicalOr)
    }

    /// `==`, `!=`, `<`, `<=`, `>` or `>=`: a comparison giving `bool`.
    pub const fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Le | Self::Gt | Self::Ge
        )
    }

    /// `<`, `<=`, `>` or `>=`, which C++20 rewrites through `<=>`.
    pub const fn is_relational(self) -> bool {
        matches!(self, Self::Lt | Self::Le | Self::Gt | Self::Ge)
    }

    /// An operator the built-in arithmetic, bitwise and comparison
    /// operators on scalars take: all but `.*`, `->*`, `<=>`, `&&` and
    /// `||`.
    pub const fn is_arithmetic(self) -> bool {
        !matches!(
            self,
            Self::PtrMemDot
                | Self::PtrMemArrow
                | Self::ThreeWay
                | Self::LogicalAnd
                | Self::LogicalOr
        )
    }
}

impl fmt::Display for BinaryOperator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.token())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_binary_token_round_trips() {
        for op in Operator::ALL {
            if let Some(b) = op.binary() {
                assert_eq!(b.operator(), *op);
                assert_eq!(BinaryOperator::from_token(op.token()), Some(b));
            }
        }
    }

    /// [expr.mptr.oper] binds tightest, then multiplicative, additive,
    /// shift, three-way, relational, equality, `&`, `^`, `|`, `&&`, `||`.
    #[test]
    fn precedence_follows_the_standard_s_grammar() {
        let levels: &[&[&str]] = &[
            &[".*", "->*"],
            &["*", "/", "%"],
            &["+", "-"],
            &["<<", ">>"],
            &["<=>"],
            &["<", "<=", ">", ">="],
            &["==", "!="],
            &["&"],
            &["^"],
            &["|"],
            &["&&"],
            &["||"],
        ];
        let mut above = None;
        for level in levels {
            let p = BinaryOperator::from_token(level[0]).unwrap().precedence();
            for t in *level {
                assert_eq!(
                    BinaryOperator::from_token(t).unwrap().precedence(),
                    p,
                    "{t}"
                );
            }
            if let Some(q) = above {
                assert!(
                    p < q,
                    "{} binds less tightly than the level above",
                    level[0]
                );
            }
            above = Some(p);
        }
    }

    #[test]
    fn function_names_keep_their_spelling() {
        assert_eq!(BinaryOperator::Add.function_name(), "operator+");
        assert_eq!(BinaryOperator::ThreeWay.function_name(), "operator<=>");
        assert_eq!(Operator::NewArray.function_name(), "operatornew[]");
        assert_eq!(
            Operator::from_function_name("operator()"),
            Some(Operator::Call)
        );
        assert_eq!(Operator::from_function_name("operator bool"), None);
    }
}
