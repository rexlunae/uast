//! Splits a STEP file into lexemes, every byte in one.

use crate::CadError;
use crate::step_lexeme::StepLexeme;
use crate::step_lexeme_kind::StepLexemeKind;

const SPECIAL: [&[u8]; 2] = [b"END-ISO-10303-21", b"ISO-10303-21"];

fn is_keyword_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Every lexeme of `source`, in order.
pub(crate) fn lex(source: &[u8]) -> Result<Vec<StepLexeme>, CadError> {
    let mut lexemes = Vec::new();
    let mut at = 0;
    while at < source.len() {
        let start = at;
        let byte = source[at];
        let rest = &source[at..];
        let digits = |from: usize| {
            from + source[from..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count()
        };
        let (kind, end) = match byte {
            b' ' | b'\t' | b'\r' | b'\n' | 0x0B | 0x0C => {
                let end = at
                    + rest
                        .iter()
                        .take_while(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0B | 0x0C))
                        .count();
                (StepLexemeKind::Space, end)
            }
            b'/' if rest.starts_with(b"/*") => {
                let close = rest[2..]
                    .windows(2)
                    .position(|pair| pair == b"*/")
                    .ok_or(CadError::Unterminated { offset: start })?;
                (StepLexemeKind::Comment, at + 2 + close + 2)
            }
            b'\'' => {
                let mut end = at + 1;
                loop {
                    match source.get(end) {
                        None => return Err(CadError::Unterminated { offset: start }),
                        Some(b'\'') if source.get(end + 1) == Some(&b'\'') => end += 2,
                        Some(b'\'') => break,
                        Some(_) => end += 1,
                    }
                }
                (StepLexemeKind::String, end + 1)
            }
            b'"' => {
                let close = rest[1..]
                    .iter()
                    .position(|&b| b == b'"')
                    .ok_or(CadError::Unterminated { offset: start })?;
                (StepLexemeKind::Binary, at + 1 + close + 1)
            }
            b'<' => {
                let close = rest[1..]
                    .iter()
                    .position(|&b| b == b'>')
                    .ok_or(CadError::Unterminated { offset: start })?;
                (StepLexemeKind::Resource, at + 1 + close + 1)
            }
            b'.' if rest
                .get(1)
                .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_') =>
            {
                let close = rest[1..]
                    .iter()
                    .position(|&b| b == b'.')
                    .filter(|&close| rest[1..1 + close].iter().all(|&b| is_keyword_byte(b)))
                    .ok_or(CadError::Unexpected { offset: start })?;
                (StepLexemeKind::Enumeration, at + 1 + close + 1)
            }
            b'#' | b'@' if rest.get(1).is_some_and(u8::is_ascii_digit) => {
                let kind = if byte == b'#' {
                    StepLexemeKind::InstanceName
                } else {
                    StepLexemeKind::OtherName
                };
                (kind, digits(at + 1))
            }
            b'#' | b'@'
                if rest
                    .get(1)
                    .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_') =>
            {
                let end = at
                    + 1
                    + rest[1..]
                        .iter()
                        .take_while(|&&b| is_keyword_byte(b))
                        .count();
                (StepLexemeKind::OtherName, end)
            }
            b'0'..=b'9' | b'+' | b'-' => {
                let mut end = if byte.is_ascii_digit() { at } else { at + 1 };
                if !source.get(end).is_some_and(u8::is_ascii_digit) {
                    return Err(CadError::Unexpected { offset: start });
                }
                end = digits(end);
                let mut kind = StepLexemeKind::Integer;
                if source.get(end) == Some(&b'.') {
                    kind = StepLexemeKind::Real;
                    end = digits(end + 1);
                    if matches!(source.get(end), Some(b'E' | b'e')) {
                        let mut exponent = end + 1;
                        if matches!(source.get(exponent), Some(b'+' | b'-')) {
                            exponent += 1;
                        }
                        if source.get(exponent).is_some_and(u8::is_ascii_digit) {
                            end = digits(exponent);
                        }
                    }
                }
                (kind, end)
            }
            _ if SPECIAL.iter().any(|special| rest.starts_with(special)) => {
                let special = SPECIAL
                    .iter()
                    .find(|special| rest.starts_with(special))
                    .expect("one matched");
                (StepLexemeKind::Keyword, at + special.len())
            }
            b'!' | b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                let from = if byte == b'!' { at + 1 } else { at };
                let end = from
                    + source[from..]
                        .iter()
                        .take_while(|&&b| is_keyword_byte(b))
                        .count();
                if end == from {
                    return Err(CadError::Unexpected { offset: start });
                }
                (StepLexemeKind::Keyword, end)
            }
            b'$' => (StepLexemeKind::Omitted, at + 1),
            b'*' => (StepLexemeKind::Derived, at + 1),
            b'(' => (StepLexemeKind::Open, at + 1),
            b')' => (StepLexemeKind::Close, at + 1),
            b',' => (StepLexemeKind::Comma, at + 1),
            b'=' => (StepLexemeKind::Equals, at + 1),
            b';' => (StepLexemeKind::Semicolon, at + 1),
            _ => return Err(CadError::Unexpected { offset: start }),
        };
        lexemes.push(StepLexeme { kind, start, end });
        at = end;
    }
    Ok(lexemes)
}
