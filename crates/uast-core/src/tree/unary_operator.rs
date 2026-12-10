use std::fmt;

use serde::{Deserialize, Serialize};

/// The operator of a unary operator `Group` (spec 0001 §5.2: `role` =
/// `unop:OP`), spelled as Python spells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnaryOperator {
    /// `-`
    Negate,
    /// `+`
    Plus,
    /// `~`
    Invert,
    /// `not` (also read from `!`)
    Not,
}

impl UnaryOperator {
    /// Every operator.
    pub const ALL: [Self; 4] = [Self::Negate, Self::Plus, Self::Invert, Self::Not];

    /// The operator's canonical spelling, as it follows `unop:`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Negate => "-",
            Self::Plus => "+",
            Self::Invert => "~",
            Self::Not => "not",
        }
    }

    /// Parses an operator spelling: the canonical one, or `!` for `not`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "!" => Some(Self::Not),
            _ => Self::ALL.into_iter().find(|op| op.as_str() == s),
        }
    }
}

impl fmt::Display for UnaryOperator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::UnaryOperator;

    #[test]
    fn spellings_round_trip() {
        for op in UnaryOperator::ALL {
            assert_eq!(UnaryOperator::parse(op.as_str()), Some(op), "{op}");
        }
        assert_eq!(UnaryOperator::parse("!"), Some(UnaryOperator::Not));
        assert_eq!(UnaryOperator::parse("++"), None);
    }
}
