//! GN's tokens (GN reference, "Grammar": tokens).
use crate::{Error, token::Token, token_kind::TokenKind};

const OPERATORS: [&str; 13] = [
    "+=", "-=", "==", "!=", "<=", ">=", "&&", "||", "=", "<", ">", "!", "+",
];

/// The tokens of `source`, comments included.
pub(crate) fn lex(source: &str, path: &str) -> Result<Vec<Token>, Error> {
    let bytes = source.as_bytes();
    let mut tokens: Vec<Token> = vec![];
    let mut at = 0;
    while at < bytes.len() {
        let c = bytes[at];
        let start = at;
        let kind = if c.is_ascii_whitespace() {
            at += 1;
            continue;
        } else if c == b'#' {
            while at < bytes.len() && bytes[at] != b'\n' {
                at += 1;
            }
            TokenKind::Comment
        } else if c == b'"' {
            at += 1;
            loop {
                match bytes.get(at) {
                    None => return Err(Error::at(path, source, start, "unterminated string")),
                    Some(b'\\') => at += 2,
                    Some(b'"') => {
                        at += 1;
                        break;
                    }
                    Some(_) => at += 1,
                }
            }
            TokenKind::String
        } else if c.is_ascii_digit()
            || (c == b'-'
                && bytes.get(at + 1).is_some_and(u8::is_ascii_digit)
                && !tokens
                    .iter()
                    .rev()
                    .find(|t| t.kind != TokenKind::Comment)
                    .is_some_and(|t| ends_value(*t, source)))
        {
            at += 1;
            while at < bytes.len() && bytes[at].is_ascii_digit() {
                at += 1;
            }
            TokenKind::Integer
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            match &source[start..at] {
                "true" | "false" => TokenKind::Boolean,
                "if" | "else" => TokenKind::Keyword,
                _ => TokenKind::Identifier,
            }
        } else if b"()[]{},.".contains(&c) {
            at += 1;
            TokenKind::Punctuation
        } else if c == b'-' {
            at += if bytes.get(at + 1) == Some(&b'=') {
                2
            } else {
                1
            };
            TokenKind::Operator
        } else if let Some(op) = OPERATORS.iter().find(|op| source[at..].starts_with(*op)) {
            at += op.len();
            TokenKind::Operator
        } else {
            let ch = source[at..].chars().next().unwrap_or('?');
            return Err(Error::at(
                path,
                source,
                start,
                format!("unexpected character {ch:?}"),
            ));
        };
        tokens.push(Token {
            kind,
            start,
            end: at,
        });
    }
    Ok(tokens)
}

/// Whether `token` ends a value, so that a `-` after it subtracts.
fn ends_value(token: Token, source: &str) -> bool {
    match token.kind {
        TokenKind::Identifier | TokenKind::Integer | TokenKind::String | TokenKind::Boolean => true,
        TokenKind::Punctuation => matches!(token.text(source), ")" | "]" | "}"),
        _ => false,
    }
}
