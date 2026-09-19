use serde::{Deserialize, Serialize};

/// The vocabulary of the `kind` attribute of `Token` nodes
/// (spec 0001 §5.2), extending the historical fragment kinds with trivia
/// and the open `other` bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenKind {
    Word,
    Number,
    Symbol,
    Whitespace,
    Comment,
    Other,
}

impl TokenKind {
    /// The canonical lowercase attribute string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Word => "word",
            Self::Number => "number",
            Self::Symbol => "symbol",
            Self::Whitespace => "whitespace",
            Self::Comment => "comment",
            Self::Other => "other",
        }
    }

    /// Parses the canonical attribute string.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "word" => Some(Self::Word),
            "number" => Some(Self::Number),
            "symbol" => Some(Self::Symbol),
            "whitespace" => Some(Self::Whitespace),
            "comment" => Some(Self::Comment),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TokenKind;

    #[test]
    fn strings_round_trip() {
        for kind in [
            TokenKind::Word,
            TokenKind::Number,
            TokenKind::Symbol,
            TokenKind::Whitespace,
            TokenKind::Comment,
            TokenKind::Other,
        ] {
            assert_eq!(TokenKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(TokenKind::parse("nonsense"), None);
    }
}
