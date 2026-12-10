use std::fmt;

use serde::{Deserialize, Serialize};

/// The `kind` attribute of `Literal` nodes: the literal vocabulary of spec
/// 0001 §5.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LiteralKind {
    String,
    Number,
    Boolean,
    None,
}

impl LiteralKind {
    /// Every kind, in the order the specification lists them.
    pub const ALL: [Self; 4] = [Self::String, Self::Number, Self::Boolean, Self::None];

    /// The canonical attribute string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::None => "none",
        }
    }

    /// Parses the canonical attribute string.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == s)
    }
}

impl fmt::Display for LiteralKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::LiteralKind;

    #[test]
    fn strings_round_trip() {
        for kind in LiteralKind::ALL {
            assert_eq!(LiteralKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(LiteralKind::parse("None"), None);
        assert_eq!(LiteralKind::parse("complex"), None);
    }
}
