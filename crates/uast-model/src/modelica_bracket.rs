//! A kind of bracket in Modelica source.

/// One of the three bracket pairs, which must close with their own kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModelicaBracket {
    Paren,
    Square,
    Brace,
}

impl ModelicaBracket {
    /// The bracket a symbol opens, if it opens one.
    pub(crate) fn opened_by(symbol: &str) -> Option<Self> {
        match symbol {
            "(" => Some(Self::Paren),
            "[" => Some(Self::Square),
            "{" => Some(Self::Brace),
            _ => None,
        }
    }

    /// The bracket a symbol closes, if it closes one.
    pub(crate) fn closed_by(symbol: &str) -> Option<Self> {
        match symbol {
            ")" => Some(Self::Paren),
            "]" => Some(Self::Square),
            "}" => Some(Self::Brace),
            _ => None,
        }
    }
}
