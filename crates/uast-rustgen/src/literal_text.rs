//! Decoding literal spellings of the code vocabulary (spec 0001 §5.2, whose
//! code seed is Python) into the values of the semantic IR.
//!
//! Each decoder either produces the exact value or says why it cannot; none
//! approximates.

use uast_semantic::Literal;

/// Decodes a `Literal kind="number"` spelling.
pub(crate) fn number(text: &str) -> Result<Literal, String> {
    let digits: String = text.chars().filter(|&c| c != '_').collect();
    if digits.is_empty() || text.starts_with('_') || text.ends_with('_') || text.contains("__") {
        return Err(format!("{text:?} is not a number literal"));
    }
    if digits.ends_with(['j', 'J']) {
        return Err(format!(
            "complex literal {text:?} has no Rust scalar equivalent"
        ));
    }
    let lower = digits.to_ascii_lowercase();
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return u128::from_str_radix(rest, radix)
                .map(|value| Literal::Integer(value.to_string()))
                .map_err(|_| {
                    format!("integer literal {text:?} is malformed or wider than 128 bits")
                });
        }
    }
    if lower.bytes().all(|b| b.is_ascii_digit()) {
        if lower.len() > 1 && lower.starts_with('0') && lower.bytes().any(|b| b != b'0') {
            return Err(format!("{text:?}: leading zeros are not a decimal integer"));
        }
        let trimmed = lower.trim_start_matches('0');
        return Ok(Literal::Integer(if trimmed.is_empty() {
            "0".into()
        } else {
            trimmed.into()
        }));
    }
    let float_shaped = lower
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'+' | b'-'))
        && lower.bytes().any(|b| b.is_ascii_digit());
    match lower.parse::<f64>() {
        Ok(value) if float_shaped && value.is_finite() => Ok(Literal::Float(lower)),
        Ok(_) if float_shaped => Err(format!("{text:?} does not fit a finite binary64 float")),
        _ => Err(format!("{text:?} is not a number literal")),
    }
}

/// Decodes a `Literal kind="boolean"` spelling.
pub(crate) fn boolean(text: &str) -> Result<Literal, String> {
    match text {
        "True" | "true" => Ok(Literal::Boolean(true)),
        "False" | "false" => Ok(Literal::Boolean(false)),
        _ => Err(format!("{text:?} is not a boolean literal")),
    }
}

/// Decodes a `Literal kind="string"` spelling: optional `r`/`u` prefix, one
/// of the four quote forms, and Python's escape sequences.
pub(crate) fn string(text: &str) -> Result<String, String> {
    let quote_at = text
        .find(['\'', '"'])
        .ok_or_else(|| format!("{text:?} is not a quoted string literal"))?;
    let prefix = text[..quote_at].to_ascii_lowercase();
    let raw = match prefix.as_str() {
        "" | "u" => false,
        "r" => true,
        _ if prefix.contains('b') => return Err(format!("bytes literal {text:?} is not a string")),
        _ if prefix.contains('f') || prefix.contains('t') => {
            return Err(format!(
                "formatted string literal {text:?} is not supported"
            ));
        }
        _ => return Err(format!("unknown string prefix in {text:?}")),
    };
    let quoted = &text[quote_at..];
    let delimiter = ["'''", "\"\"\"", "'", "\""]
        .into_iter()
        .find(|d| quoted.len() >= 2 * d.len() && quoted.starts_with(d) && quoted.ends_with(d))
        .ok_or_else(|| format!("{text:?} has unbalanced quotes"))?;
    let body = &quoted[delimiter.len()..quoted.len() - delimiter.len()];
    if raw {
        return Ok(body.to_string());
    }
    unescape(body).map_err(|message| format!("{text:?}: {message}"))
}

fn unescape(body: &str) -> Result<String, String> {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(escape) = chars.next() else {
            return Err("trailing backslash".into());
        };
        match escape {
            '\n' => {}
            '\\' => out.push('\\'),
            '\'' => out.push('\''),
            '"' => out.push('"'),
            'a' => out.push('\u{7}'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'v' => out.push('\u{b}'),
            '0'..='7' => {
                let mut value = escape.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    match chars.peek().and_then(|d| d.to_digit(8)) {
                        Some(d) => {
                            value = value * 8 + d;
                            chars.next();
                        }
                        None => break,
                    }
                }
                out.push(char::from_u32(value).ok_or("octal escape out of range")?);
            }
            'x' | 'u' | 'U' => {
                let width = match escape {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let hex: String = (0..width).filter_map(|_| chars.next()).collect();
                let value = (hex.len() == width)
                    .then(|| u32::from_str_radix(&hex, 16).ok())
                    .flatten()
                    .ok_or_else(|| format!("truncated \\{escape} escape"))?;
                out.push(
                    char::from_u32(value)
                        .ok_or_else(|| format!("\\{escape}{hex} is not a Unicode scalar value"))?,
                );
            }
            'N' => return Err("named Unicode escapes (\\N{...}) are not supported".into()),
            other => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{boolean, number, string};
    use uast_semantic::Literal;

    #[test]
    fn numbers_decode_exactly_or_fail() {
        assert_eq!(number("1_000"), Ok(Literal::Integer("1000".into())));
        assert_eq!(number("0xff"), Ok(Literal::Integer("255".into())));
        assert_eq!(number("0"), Ok(Literal::Integer("0".into())));
        assert_eq!(number("2.5e3"), Ok(Literal::Float("2.5e3".into())));
        assert!(number("007").is_err());
        assert!(number("1j").is_err());
        assert!(number("1e400").is_err());
        assert!(number("inf").is_err());
    }

    #[test]
    fn strings_follow_python_escapes() {
        assert_eq!(string(r#""a\tb\x41é""#), Ok("a\tbAé".into()));
        assert_eq!(string(r"r'a\n'"), Ok(r"a\n".into()));
        assert_eq!(string("'''x'y'''"), Ok("x'y".into()));
        assert_eq!(string(r#""\q""#), Ok(r"\q".into()));
        assert!(string("b'x'").is_err());
        assert!(string("f'{x}'").is_err());
        assert!(string("'open").is_err());
    }

    #[test]
    fn booleans_accept_both_spellings() {
        assert_eq!(boolean("True"), Ok(Literal::Boolean(true)));
        assert_eq!(boolean("false"), Ok(Literal::Boolean(false)));
        assert!(boolean("yes").is_err());
    }
}
