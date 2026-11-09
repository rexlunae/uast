//! Splits Modelica source into tokens.

use crate::ModelicaError;
use crate::modelica_token::ModelicaToken;
use crate::modelica_token_kind::ModelicaTokenKind;

/// The operators of two characters, tried before those of one.
const PAIRS: [&str; 10] = ["==", "<>", "<=", ">=", ":=", ".+", ".-", ".*", "./", ".^"];

/// Every token of `source`, trivia included, so that they spell it.
pub(crate) fn lex(source: &str) -> Result<Vec<ModelicaToken>, ModelicaError> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let byte = bytes[at];
        let kind = if byte.is_ascii_whitespace() {
            while at < bytes.len() && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            ModelicaTokenKind::Space
        } else if bytes[at..].starts_with(b"//") {
            while at < bytes.len() && bytes[at] != b'\n' {
                at += 1;
            }
            ModelicaTokenKind::Comment
        } else if bytes[at..].starts_with(b"/*") {
            let end = source[at + 2..]
                .find("*/")
                .ok_or(ModelicaError::Unterminated { offset: start })?;
            at += 2 + end + 2;
            ModelicaTokenKind::Comment
        } else if byte.is_ascii_alphabetic() || byte == b'_' {
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            ModelicaTokenKind::Ident
        } else if byte == b'\'' || byte == b'"' {
            at = quoted(bytes, at)?;
            if byte == b'"' {
                ModelicaTokenKind::String
            } else {
                ModelicaTokenKind::Ident
            }
        } else if byte.is_ascii_digit() {
            at = number(bytes, at);
            ModelicaTokenKind::Number
        } else if let Some(pair) = PAIRS
            .iter()
            .find(|pair| bytes[at..].starts_with(pair.as_bytes()))
        {
            at += pair.len();
            ModelicaTokenKind::Symbol
        } else if b"()[]{},;:.=+-*/^<>".contains(&byte) {
            at += 1;
            ModelicaTokenKind::Symbol
        } else {
            return Err(ModelicaError::Unexpected { offset: start });
        };
        tokens.push(ModelicaToken {
            kind,
            start,
            end: at,
        });
    }
    Ok(tokens)
}

/// The end of the string or quoted identifier opening at `start`.
fn quoted(bytes: &[u8], start: usize) -> Result<usize, ModelicaError> {
    let quote = bytes[start];
    let mut at = start + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            byte if byte == quote => return Ok(at + 1),
            _ => at += 1,
        }
    }
    Err(ModelicaError::Unterminated { offset: start })
}

/// The end of the unsigned number starting at `start`: digits, an optional
/// fraction, and an optional exponent.
fn number(bytes: &[u8], start: usize) -> usize {
    let digits = |mut at: usize| {
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            at += 1;
        }
        at
    };
    let mut at = digits(start);
    if bytes.get(at) == Some(&b'.') {
        at = digits(at + 1);
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        let mut exponent = at + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        if bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
            at = digits(exponent);
        }
    }
    at
}
