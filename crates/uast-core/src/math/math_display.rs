//! Whether a formula is set inline with text or as a block of its own.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Whether a formula is set inline with text or as a block of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MathDisplay {
    /// Inline with the surrounding text (`$…$`, `\(…\)`).
    #[serde(rename = "inline")]
    Inline,
    /// A displayed block (`$$…$$`, `\[…\]`, `display="block"`).
    #[serde(rename = "block")]
    Block,
}

impl MathDisplay {
    /// Every value, in declaration order.
    pub const ALL: [Self; 2] = [Self::Inline, Self::Block];

    /// The name written in an attribute (MathML's spelling where MathML has one).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Inline => "inline",
            Self::Block => "block",
        }
    }

    /// The value a name names, the inverse of `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.name() == name)
    }
}

impl fmt::Display for MathDisplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::MathDisplay;

    #[test]
    fn names_round_trip() {
        for value in MathDisplay::ALL {
            assert_eq!(MathDisplay::from_name(value.name()), Some(value));
            assert_eq!(value.to_string(), value.name());
            let json = serde_json::to_string(&value).expect("serialize");
            assert_eq!(json, format!("\"{}\"", value.name()));
        }
        assert_eq!(MathDisplay::from_name("no-such-value"), None);
    }
}
