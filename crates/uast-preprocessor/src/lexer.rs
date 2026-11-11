//! Preprocessing tokens (C11 6.4, C++ [lex.pptoken]).
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Ident,
    Number,
    Char,
    Str,
    Punct,
    /// `<...>` after `#include`.
    HeaderName,
    /// A byte no other kind takes, such as a lone `'` or `\`.
    Other,
    /// Stands for an empty macro argument around `##`; never emitted.
    Placemarker,
}

/// Where a token was written: a file, by index, and a byte offset in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Origin {
    pub(crate) file: u32,
    pub(crate) offset: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub(crate) kind: Kind,
    pub(crate) text: Rc<str>,
    /// Whitespace comes before it on its line.
    pub(crate) space: bool,
    /// It is the first token of its line.
    pub(crate) line_start: bool,
    pub(crate) origin: Origin,
    /// Where its spelling ends in the file, past any line splices.
    pub(crate) end: u32,
    /// Macros it may no longer expand (its hide set).
    pub(crate) hide: Option<Rc<Vec<Rc<str>>>>,
}

impl Token {
    pub(crate) fn is(&self, kind: Kind, text: &str) -> bool {
        self.kind == kind && &*self.text == text
    }
    pub(crate) fn punct(&self, text: &str) -> bool {
        self.is(Kind::Punct, text)
    }
    pub(crate) fn hidden(&self, name: &str) -> bool {
        self.hide
            .as_ref()
            .is_some_and(|set| set.iter().any(|n| &**n == name))
    }
}

/// Longest first, so the first match is the longest.
const PUNCTUATORS: &[&str] = &[
    "%:%:", "...", "<<=", ">>=", "<=>", "->*", "##", "<<", ">>", "->", "++", "--", "<=", ">=",
    "==", "!=", "&&", "||", "*=", "/=", "%=", "+=", "-=", "&=", "^=", "|=", "::", ".*", "<:", ":>",
    "<%", "%>", "%:", "{", "}", "[", "]", "(", ")", ";", ":", "?", ".", "~", "!", "+", "-", "*",
    "/", "%", "^", "&", "|", "=", "<", ">", ",", "#",
];

pub(crate) fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$' || b >= 0x80
}
pub(crate) fn is_ident_continue(b: u8) -> bool {
    is_ident_start(b) || b.is_ascii_digit()
}

/// Splits `source` into tokens. Backslash-newlines are removed first
/// (translation phase 2) and comments become whitespace; offsets are those
/// of the original bytes. Text a token cannot be read from becomes `Other`
/// tokens, so text in a skipped conditional never fails to lex.
pub(crate) fn lex(source: &[u8], file: u32) -> Vec<Token> {
    // Phase 2: each kept byte and its offset in `source`.
    let mut bytes = Vec::with_capacity(source.len());
    let mut offsets = Vec::with_capacity(source.len());
    let mut i = 0;
    while i < source.len() {
        if source[i] == b'\\' {
            let mut j = i + 1;
            if source.get(j) == Some(&b'\r') {
                j += 1;
            }
            if source.get(j) == Some(&b'\n') {
                i = j + 1;
                continue;
            }
        }
        bytes.push(source[i]);
        offsets.push(i as u32);
        i += 1;
    }
    let b = &bytes[..];
    let mut tokens: Vec<Token> = vec![];
    let mut i = 0;
    let mut space = false;
    let mut line_start = true;
    // Tokens so far on this line, to see `# include <`.
    let mut on_line: Vec<usize> = vec![];
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line_start = true;
            space = false;
            on_line.clear();
            i += 1;
            continue;
        }
        if c == b' ' || c == b'\t' || c == b'\r' || c == 0x0b || c == 0x0c {
            space = true;
            i += 1;
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            space = true;
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i += 2;
            while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                i += 1;
            }
            i = (i + 2).min(b.len());
            space = true;
            continue;
        }
        let start = i;
        let header = c == b'<' && {
            let texts: Vec<&str> = on_line.iter().map(|&t| &*tokens[t].text).collect();
            texts.len() == 2
                && texts[0] == "#"
                && matches!(texts[1], "include" | "include_next" | "import")
        };
        let kind = if header
            && let Some(end) = b[i..].iter().position(|&x| x == b'>' || x == b'\n')
            && b[i + end] == b'>'
        {
            i += end + 1;
            Kind::HeaderName
        } else if is_ident_start(c) {
            while i < b.len() && is_ident_continue(b[i]) {
                i += 1;
            }
            let word = &b[start..i];
            let raw = matches!(word, b"R" | b"u8R" | b"uR" | b"UR" | b"LR");
            let prefix = matches!(word, b"L" | b"u" | b"U" | b"u8");
            if raw && b.get(i) == Some(&b'"') {
                match raw_string(b, i) {
                    Some(end) => {
                        i = end;
                        Kind::Str
                    }
                    None => Kind::Ident,
                }
            } else if prefix && matches!(b.get(i), Some(b'"' | b'\'')) {
                match quoted(b, i) {
                    Some(end) => {
                        let kind = if b[i] == b'"' { Kind::Str } else { Kind::Char };
                        i = end;
                        kind
                    }
                    None => Kind::Ident,
                }
            } else {
                Kind::Ident
            }
        } else if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            i += 1;
            while i < b.len() {
                let x = b[i];
                let exponent = matches!(x, b'e' | b'E' | b'p' | b'P')
                    && matches!(b.get(i + 1), Some(b'+' | b'-'));
                let separator =
                    x == b'\'' && b.get(i + 1).is_some_and(|&y| y.is_ascii_alphanumeric());
                if exponent || separator {
                    i += 2;
                } else if is_ident_continue(x) || x == b'.' {
                    i += 1;
                } else {
                    break;
                }
            }
            Kind::Number
        } else if c == b'"' || c == b'\'' {
            match quoted(b, i) {
                Some(end) => {
                    i = end;
                    if c == b'"' { Kind::Str } else { Kind::Char }
                }
                None => {
                    i += 1;
                    Kind::Other
                }
            }
        } else if let Some(p) = PUNCTUATORS
            .iter()
            .find(|p| b[i..].starts_with(p.as_bytes()))
        {
            i += p.len();
            Kind::Punct
        } else {
            // One whole UTF-8 character, or one byte.
            i += 1;
            while i < b.len() && (b[i] & 0xc0) == 0x80 {
                i += 1;
            }
            Kind::Other
        };
        let text = String::from_utf8_lossy(&b[start..i]);
        on_line.push(tokens.len());
        tokens.push(Token {
            kind,
            text: Rc::from(&*text),
            space,
            line_start,
            origin: Origin {
                file,
                offset: offsets[start],
            },
            end: offsets[i - 1] + 1,
            hide: None,
        });
        space = false;
        line_start = false;
    }
    tokens
}

/// The end of the string or character literal whose quote is at `i`, if it
/// closes on its line.
fn quoted(b: &[u8], i: usize) -> Option<usize> {
    let quote = b[i];
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'\n' => return None,
            x if x == quote => return Some(j + 1),
            _ => j += 1,
        }
    }
    None
}

/// The end of the raw string literal whose `"` is at `i`.
fn raw_string(b: &[u8], i: usize) -> Option<usize> {
    let open = i + 1 + b[i + 1..].iter().position(|&x| x == b'(')?;
    let delimiter = &b[i + 1..open];
    if delimiter.len() > 16
        || delimiter
            .iter()
            .any(|&x| x == b' ' || x == b')' || x == b'\\')
    {
        return None;
    }
    let mut close = Vec::with_capacity(delimiter.len() + 2);
    close.push(b')');
    close.extend_from_slice(delimiter);
    close.push(b'"');
    let end = b[open..].windows(close.len()).position(|w| w == close)?;
    Some(open + end + close.len())
}

/// Lexes `text` as exactly one token, for `##`.
pub(crate) fn single(text: &str) -> Option<Kind> {
    let tokens = lex(text.as_bytes(), 0);
    match tokens.as_slice() {
        [one] if &*one.text == text && one.kind != Kind::Other => Some(one.kind),
        [] => Some(Kind::Placemarker),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(source: &str) -> Vec<String> {
        lex(source.as_bytes(), 0)
            .iter()
            .map(|t| t.text.to_string())
            .collect()
    }

    #[test]
    fn tokens() {
        assert_eq!(
            texts("a+=b>>=1.5e+3 u8\"x\" 'y' R\"d(a)\"b)d\" x/* c */y // z\n#"),
            [
                "a",
                "+=",
                "b",
                ">>=",
                "1.5e+3",
                "u8\"x\"",
                "'y'",
                "R\"d(a)\"b)d\"",
                "x",
                "y",
                "#"
            ]
        );
        assert_eq!(texts("#include <a/b.h>\n"), ["#", "include", "<a/b.h>"]);
        assert_eq!(texts("a < b"), ["a", "<", "b"]);
        assert_eq!(texts("1'000'000"), ["1'000'000"]);
    }

    #[test]
    fn splices_and_lines() {
        let tokens = lex(b"ab\\\ncd\n  e", 0);
        assert_eq!(&*tokens[0].text, "abcd");
        assert!(tokens[1].line_start && tokens[1].space);
        assert_eq!(tokens[1].origin.offset, 9);
    }

    #[test]
    fn unterminated_quotes_do_not_stop_lexing() {
        assert_eq!(texts("don't\nx"), ["don", "'", "t", "x"]);
    }
}
