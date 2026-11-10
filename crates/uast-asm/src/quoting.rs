//! How a syntax writes string and character constants.

/// How a syntax quotes text, so a comment marker, separator, comma or bracket inside a
/// constant is never read as punctuation.
///
/// Every syntax writes strings in double quotes with backslash escapes. Single quotes
/// differ: GNU `as` writes a character constant as a quote and one character, with the
/// closing quote optional (`'a` and `'a'` are both `97`), while NASM and MASM quote whole
/// strings in single quotes (`'hello'`), and MASM doubles a quote to include one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quoting {
    /// GNU `as`: `'c`, `'c'` and `'\n'` are character constants.
    Gnu,
    /// NASM and MASM: `'…'` is a string, closed by the next unpaired quote.
    Paired,
    /// GNU `as` for the Z80, where a quote straight after a name is a prime on it (the
    /// shadow register pair `af'`), not the start of a constant.
    Primed,
}

impl Quoting {
    /// If a constant starts at byte `index` of `text`, its length in bytes and whether
    /// it was closed.
    pub(crate) fn literal_at(self, text: &str, index: usize) -> Option<(usize, bool)> {
        let primed = self == Quoting::Primed
            && text.as_bytes().get(index) == Some(&b'\'')
            && text[..index]
                .bytes()
                .next_back()
                .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
        if primed {
            return None;
        }
        self.literal(&text[index..])
    }

    /// If `text` starts with a constant, its length in bytes and whether it was closed.
    /// A constant never runs past the end of its line.
    pub(crate) fn literal(self, text: &str) -> Option<(usize, bool)> {
        let bytes = text.as_bytes();
        match bytes.first()? {
            b'"' => Some(closed_by(bytes, b'"', true)),
            b'\'' => Some(match self {
                Quoting::Paired => closed_by(bytes, b'\'', false),
                Quoting::Gnu | Quoting::Primed => {
                    let mut end = 1;
                    match bytes.get(1) {
                        None | Some(b'\n') => return Some((1, false)),
                        Some(b'\\') => end += 2,
                        Some(_) => {
                            end += text[1..].chars().next().map_or(1, char::len_utf8);
                        }
                    }
                    end = end.min(bytes.len());
                    if bytes.get(end) == Some(&b'\'') {
                        end += 1;
                    }
                    (end, true)
                }
            }),
            _ => None,
        }
    }
}

/// The length of a constant opened by `quote` at the start of `bytes`, and whether it
/// closed before its line ended. With `escapes`, a backslash takes the next byte with
/// it; without, a doubled quote stands for one.
fn closed_by(bytes: &[u8], quote: u8, escapes: bool) -> (usize, bool) {
    let mut index = 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\n' => return (index, false),
            b'\\' if escapes => index += 2,
            byte if byte == quote => {
                if !escapes && bytes.get(index + 1) == Some(&quote) {
                    index += 2;
                    continue;
                }
                return (index + 1, true);
            }
            _ => index += 1,
        }
    }
    (bytes.len(), false)
}

#[cfg(test)]
mod tests {
    use super::Quoting;

    #[test]
    fn constants_end_where_their_syntax_says() {
        assert_eq!(Quoting::Gnu.literal("\"a;b\" x"), Some((5, true)));
        assert_eq!(Quoting::Gnu.literal("\"a\\\"b\""), Some((6, true)));
        assert_eq!(Quoting::Gnu.literal("\"open\nnext"), Some((5, false)));
        assert_eq!(Quoting::Gnu.literal("'a, 'b"), Some((2, true)));
        assert_eq!(Quoting::Gnu.literal("'a'"), Some((3, true)));
        assert_eq!(Quoting::Gnu.literal("'\\n'"), Some((4, true)));
        assert_eq!(Quoting::Gnu.literal("';'"), Some((3, true)));
        assert_eq!(Quoting::Paired.literal("'a;b', 0"), Some((5, true)));
        assert_eq!(Quoting::Paired.literal("'it''s'"), Some((7, true)));
        assert_eq!(Quoting::Paired.literal("'open"), Some((5, false)));
        assert_eq!(Quoting::Gnu.literal("x"), None);
        assert_eq!(Quoting::Gnu.literal_at("ex af,af'", 8), Some((1, false)));
        assert_eq!(Quoting::Primed.literal_at("ex af,af'", 8), None);
        assert_eq!(Quoting::Primed.literal_at("ld a,'x'", 5), Some((3, true)));
    }
}
