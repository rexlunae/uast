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

    /// The kind of the token whose text is `text`.
    ///
    /// The first scalar decides, because a fragment never holds two classes: the
    /// text layer splits wherever the class changes. Std names the classes the
    /// pre-tokenizers split on, so the ladder here is the segmenter's ladder —
    /// white space, then `\p{L}`, then `\p{N}`, and everything else for the
    /// punctuation-and-symbol run.
    ///
    /// `Comment` is never returned: neither checkpoint has a comment class, so a
    /// comment token comes only from a dialect grammar that recognizes one.
    pub fn of_text(text: &str) -> Self {
        match text.chars().next() {
            None => Self::Other,
            Some(first) if first.is_whitespace() => Self::Whitespace,
            Some(first) if first.is_alphabetic() => Self::Word,
            Some(first) if first.is_numeric() => Self::Number,
            Some(_) => Self::Symbol,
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

    #[test]
    fn text_is_classified_by_its_first_scalar() {
        assert_eq!(TokenKind::of_text("hi"), TokenKind::Word);
        assert_eq!(TokenKind::of_text("42"), TokenKind::Number);
        assert_eq!(TokenKind::of_text(", "), TokenKind::Symbol);
        assert_eq!(TokenKind::of_text(" "), TokenKind::Whitespace);
        assert_eq!(TokenKind::of_text(""), TokenKind::Other);
    }
}
