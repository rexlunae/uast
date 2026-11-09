//! Where an operator stands relative to its operands (MathML's `form`).

use serde::{Deserialize, Serialize};
use std::fmt;

/// Where an operator stands relative to its operands (MathML's `form`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OperatorForm {
    /// Before its operand (`-x`, `¬p`).
    #[serde(rename = "prefix")]
    Prefix,
    /// Between two operands (`a - b`).
    #[serde(rename = "infix")]
    Infix,
    /// After its operand (`n!`, `f′`).
    #[serde(rename = "postfix")]
    Postfix,
}

impl OperatorForm {
    /// Every value, in declaration order.
    pub const ALL: [Self; 3] = [Self::Prefix, Self::Infix, Self::Postfix];

    /// The name written in an attribute (MathML's spelling where MathML has one).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Prefix => "prefix",
            Self::Infix => "infix",
            Self::Postfix => "postfix",
        }
    }

    /// The value a name names, the inverse of `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.name() == name)
    }
}

impl fmt::Display for OperatorForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::OperatorForm;

    #[test]
    fn names_round_trip() {
        for value in OperatorForm::ALL {
            assert_eq!(OperatorForm::from_name(value.name()), Some(value));
            assert_eq!(value.to_string(), value.name());
            let json = serde_json::to_string(&value).expect("serialize");
            assert_eq!(json, format!("\"{}\"", value.name()));
        }
        assert_eq!(OperatorForm::from_name("no-such-value"), None);
    }
}
