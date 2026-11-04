use crate::Fragment;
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

    /// The kind a token built from `fragment` carries.
    ///
    /// Fragments are the classes the model pre-tokenizers split text into, so
    /// this projection fills four of the six kinds. `Comment` is never derived
    /// from text — neither checkpoint has a comment class, so a comment token
    /// comes only from a dialect grammar that recognizes one — and `Other` is
    /// reserved for a fragment the lexer could not classify at all.
    pub fn of(fragment: &Fragment) -> Self {
        match fragment {
            Fragment::Word(_) => Self::Word,
            Fragment::Number(_) => Self::Number,
            Fragment::Symbol(_) => Self::Symbol,
            Fragment::Whitespace(_) => Self::Whitespace,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TokenKind;
    use crate::Fragment;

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

    #[test]
    fn fragments_project_onto_the_token_vocabulary() {
        assert_eq!(
            TokenKind::of(&Fragment::Word("hi".to_string())),
            TokenKind::Word
        );
        assert_eq!(
            TokenKind::of(&Fragment::Number("7".to_string())),
            TokenKind::Number
        );
        assert_eq!(
            TokenKind::of(&Fragment::Symbol(",".to_string())),
            TokenKind::Symbol
        );
        assert_eq!(
            TokenKind::of(&Fragment::Whitespace(" ".to_string())),
            TokenKind::Whitespace
        );
    }
}
