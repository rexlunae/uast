use crate::Error;
use crate::node_support::{error, text};
use tree_sitter::Node;

/// Decodes a Go string literal (interpreted or raw) to its text.
pub(crate) fn string_literal(node: Node<'_>, source: &str) -> Result<String, Error> {
    let raw = text(node, source);
    if let Some(inner) = raw.strip_prefix('`').and_then(|s| s.strip_suffix('`')) {
        return Ok(inner.replace('\r', ""));
    }
    let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return Err(error(node, format!("invalid string literal {raw:?}")));
    };
    unquote_interpreted(node, inner)
}

pub(crate) fn unquote_interpreted(node: Node<'_>, inner: &str) -> Result<String, Error> {
    let mut out = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(escape) = chars.next() else {
            return Err(error(node, "unterminated string escape"));
        };
        match escape {
            'a' => out.push('\u{7}'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'v' => out.push('\u{b}'),
            '\\' => out.push('\\'),
            '\'' => out.push('\''),
            '"' => out.push('"'),
            'x' => {
                let digits: String = chars.by_ref().take(2).collect();
                let value = u32::from_str_radix(&digits, 16)
                    .map_err(|_| error(node, format!("invalid hex escape \\x{digits}")))?;
                out.push(char::from_u32(value).unwrap_or('\u{fffd}'));
            }
            'u' => {
                let digits: String = chars.by_ref().take(4).collect();
                out.push(decode_unicode_escape(node, &digits)?);
            }
            'U' => {
                let digits: String = chars.by_ref().take(8).collect();
                out.push(decode_unicode_escape(node, &digits)?);
            }
            '0'..='7' => {
                let mut digits = String::from(escape);
                for _ in 0..2 {
                    if let Some(&next) = chars.peek()
                        && ('0'..='7').contains(&next)
                    {
                        digits.push(next);
                        chars.next();
                    }
                }
                let value = u32::from_str_radix(&digits, 8)
                    .map_err(|_| error(node, format!("invalid octal escape \\{digits}")))?;
                out.push(char::from_u32(value).unwrap_or('\u{fffd}'));
            }
            other => out.push(other),
        }
    }
    Ok(out)
}

fn decode_unicode_escape(node: Node<'_>, digits: &str) -> Result<char, Error> {
    let value = u32::from_str_radix(digits, 16)
        .map_err(|_| error(node, format!("invalid unicode escape \\{digits}")))?;
    char::from_u32(value).ok_or_else(|| error(node, "unicode escape is not a scalar value"))
}

/// Decodes a Go rune literal to its scalar value.
pub(crate) fn rune_literal(node: Node<'_>, source: &str) -> Result<char, Error> {
    let raw = text(node, source);
    let inner = raw
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .ok_or_else(|| error(node, "invalid rune literal"))?;
    let decoded = if inner.starts_with('\\') {
        unquote_interpreted(node, &format!("\\{inner}"))?
    } else {
        inner.to_string()
    };
    let mut chars = decoded.chars();
    let Some(value) = chars.next() else {
        return Err(error(node, "empty rune literal"));
    };
    if chars.next().is_some() {
        return Err(error(node, "rune literal holds more than one character"));
    }
    Ok(value)
}
