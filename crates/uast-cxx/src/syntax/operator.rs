use std::fmt;

use super::{AssignOperator, BinaryOperator};

/// Declares [`Operator`] with each variant's spelling, written once: the
/// token (`+`) and the name of the function that overloads it
/// (`operator+`) both come from it.
macro_rules! operators {
    ($($(#[$doc:meta])* $variant:ident => $token:literal,)*) => {
        /// A C++ operator as written: one of the punctuators an
        /// expression applies, or the operator an `operator` function
        /// names (`operator()`, `operator new[]`). One token may be several
        /// operators (`*` multiplies and dereferences); which one is read
        /// where it is used, as [`BinaryOperator`] or [`AssignOperator`].
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Operator {
            $($(#[$doc])* $variant,)*
        }

        impl Operator {
            /// Every operator.
            pub const ALL: &'static [Operator] = &[$(Operator::$variant,)*];

            /// The operator as written: `+`, `<<=`, `()`, `new[]`.
            pub const fn token(self) -> &'static str {
                match self {
                    $(Operator::$variant => $token,)*
                }
            }

            /// The name of the function that overloads it, as a
            /// declaration of `operator +` is named: `operator+`,
            /// `operatornew[]`.
            pub const fn function_name(self) -> &'static str {
                match self {
                    $(Operator::$variant => concat!("operator", $token),)*
                }
            }

            /// The operator whose spelling is `token`, if one is.
            pub fn from_token(token: &str) -> Option<Self> {
                Some(match token {
                    $($token => Operator::$variant,)*
                    _ => return None,
                })
            }
        }
    };
}

operators! {
    Plus => "+",
    Minus => "-",
    Star => "*",
    Slash => "/",
    Percent => "%",
    Caret => "^",
    Amp => "&",
    Pipe => "|",
    Tilde => "~",
    Exclaim => "!",
    Assign => "=",
    Less => "<",
    Greater => ">",
    PlusAssign => "+=",
    MinusAssign => "-=",
    StarAssign => "*=",
    SlashAssign => "/=",
    PercentAssign => "%=",
    CaretAssign => "^=",
    AmpAssign => "&=",
    PipeAssign => "|=",
    EqualEqual => "==",
    ExclaimEqual => "!=",
    LessEqual => "<=",
    GreaterEqual => ">=",
    Spaceship => "<=>",
    AmpAmp => "&&",
    PipePipe => "||",
    LessLess => "<<",
    GreaterGreater => ">>",
    LessLessAssign => "<<=",
    GreaterGreaterAssign => ">>=",
    PlusPlus => "++",
    MinusMinus => "--",
    Comma => ",",
    ArrowStar => "->*",
    Arrow => "->",
    /// `.*`, which no function overloads.
    DotStar => ".*",
    Call => "()",
    Subscript => "[]",
    New => "new",
    NewArray => "new[]",
    Delete => "delete",
    DeleteArray => "delete[]",
    CoAwait => "co_await",
}

impl Operator {
    /// The operator an operator function's name names: `Plus` for
    /// `operator+`. A name that is not an operator function's, a
    /// conversion function's included, names none.
    pub fn from_function_name(name: &str) -> Option<Self> {
        Self::from_token(name.strip_prefix("operator")?)
    }

    /// The binary operator this token is between two operands, if it is
    /// one.
    pub fn binary(self) -> Option<BinaryOperator> {
        BinaryOperator::from_operator(self)
    }

    /// The assignment this token is, if it is one.
    pub fn assignment(self) -> Option<AssignOperator> {
        AssignOperator::from_operator(self)
    }
}

impl fmt::Display for Operator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.token())
    }
}
