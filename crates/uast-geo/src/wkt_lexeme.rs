//! One lexical unit of well-known text.

use uast_core::TokenKind;

/// A word, a number, a symbol or a run of whitespace, by its byte range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lexeme {
    pub(crate) kind: TokenKind,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl Lexeme {
    /// Splits text into lexemes. Every byte is in exactly one, so the tree that
    /// keeps them all writes the text back unchanged. A byte that starts nothing
    /// WKT knows is a lexeme of kind `Other`, which the reader then refuses.
    pub(crate) fn split(source: &str) -> Vec<Self> {
        let bytes = source.as_bytes();
        let mut lexemes = Vec::new();
        let mut offset = 0;
        while offset < bytes.len() {
            let start = offset;
            let byte = bytes[offset];
            let kind = if byte.is_ascii_whitespace() {
                while offset < bytes.len() && bytes[offset].is_ascii_whitespace() {
                    offset += 1;
                }
                TokenKind::Whitespace
            } else if byte.is_ascii_alphabetic() || byte == b'_' {
                while offset < bytes.len()
                    && (bytes[offset].is_ascii_alphanumeric() || bytes[offset] == b'_')
                {
                    offset += 1;
                }
                TokenKind::Word
            } else if byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.') {
                offset = number_end(bytes, offset);
                if offset == start {
                    offset += 1;
                    TokenKind::Other
                } else {
                    TokenKind::Number
                }
            } else if matches!(byte, b'(' | b')' | b',' | b'=' | b';') {
                offset += 1;
                TokenKind::Symbol
            } else {
                // One whole character, so a span never splits UTF-8.
                offset += source[offset..].chars().next().map_or(1, char::len_utf8);
                TokenKind::Other
            };
            lexemes.push(Self {
                kind,
                start,
                end: offset,
            });
        }
        lexemes
    }
}

/// Where a number that starts at `start` ends: an optional sign, digits with an
/// optional fraction (or a fraction alone), and an optional exponent. Returns
/// `start` when no digits follow.
fn number_end(bytes: &[u8], start: usize) -> usize {
    let digits = |mut at: usize| {
        let from = at;
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            at += 1;
        }
        (at, at > from)
    };
    let mut at = start;
    if matches!(bytes.get(at), Some(b'-' | b'+')) {
        at += 1;
    }
    let (after_int, has_int) = digits(at);
    at = after_int;
    let mut has_fraction = false;
    if bytes.get(at) == Some(&b'.') {
        let (after_fraction, digits_found) = digits(at + 1);
        if digits_found || has_int {
            at = after_fraction;
            has_fraction = digits_found;
        }
    }
    if !has_int && !has_fraction {
        return start;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        let mut exponent = at + 1;
        if matches!(bytes.get(exponent), Some(b'-' | b'+')) {
            exponent += 1;
        }
        let (after_exponent, digits_found) = digits(exponent);
        if digits_found {
            at = after_exponent;
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use super::Lexeme;
    use uast_core::TokenKind;

    #[test]
    fn every_byte_is_in_one_lexeme() {
        let source = "SRID=4326;POINT Z (-1.5e3 .5 +2)";
        let lexemes = Lexeme::split(source);
        let rebuilt: String = lexemes.iter().map(|l| &source[l.start..l.end]).collect();
        assert_eq!(rebuilt, source);
        let numbers: Vec<_> = lexemes
            .iter()
            .filter(|l| l.kind == TokenKind::Number)
            .map(|l| &source[l.start..l.end])
            .collect();
        assert_eq!(numbers, ["4326", "-1.5e3", ".5", "+2"]);
    }

    #[test]
    fn a_lone_sign_is_not_a_number() {
        let lexemes = Lexeme::split("- é");
        assert_eq!(lexemes[0].kind, TokenKind::Other);
        assert_eq!(lexemes[2].kind, TokenKind::Other);
        assert_eq!(lexemes[2].end - lexemes[2].start, 2);
    }
}
