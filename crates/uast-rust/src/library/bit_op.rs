//! The operators `&`, `|` and `^`, which the runtime does on booleans,
//! integers, sets and the program's own types alike.

use std::fmt;

/// A bitwise operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BitOp {
    /// `&`
    And,
    /// `|`
    Or,
    /// `^`
    Xor,
}

impl BitOp {
    /// The operator as Rust writes it, for messages.
    pub(crate) const fn symbol(self) -> &'static str {
        match self {
            Self::And => "&",
            Self::Or => "|",
            Self::Xor => "^",
        }
    }

    /// The method of the operator's trait a type of the program
    /// implements.
    pub(crate) const fn member_name(self) -> &'static str {
        match self {
            Self::And => "bitand",
            Self::Or => "bitor",
            Self::Xor => "bitxor",
        }
    }

    pub(crate) const fn bools(self, a: bool, b: bool) -> bool {
        match self {
            Self::And => a & b,
            Self::Or => a | b,
            Self::Xor => a ^ b,
        }
    }

    pub(crate) const fn ints(self, a: i128, b: i128) -> i128 {
        match self {
            Self::And => a & b,
            Self::Or => a | b,
            Self::Xor => a ^ b,
        }
    }
}

impl fmt::Display for BitOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}
