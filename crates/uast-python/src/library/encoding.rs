//! The text encodings the library knows.

/// A text encoding, as Python names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Encoding {
    Utf8,
    Ascii,
    Latin1,
    /// Latin-1 with Python's string escapes (`unicode_escape`).
    UnicodeEscape,
    /// Windows' Western code page: Latin-1 but for 0x80 to 0x9f.
    Cp1252,
}

impl Encoding {
    /// The encoding Python knows by `name` (in any case, with `_` or `-`),
    /// when it is one of these.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().replace('_', "-").as_str() {
            "utf-8" | "utf8" | "u8" => Encoding::Utf8,
            "ascii" | "us-ascii" | "646" => Encoding::Ascii,
            "latin-1" | "latin1" | "iso-8859-1" | "iso8859-1" | "l1" | "8859" => Encoding::Latin1,
            "unicode-escape" => Encoding::UnicodeEscape,
            "cp1252" | "windows-1252" | "1252" => Encoding::Cp1252,
            _ => return None,
        })
    }
}

/// What code page 1252 has at 0x80 to 0x9f; five of them are not
/// assigned.
const CP1252_HIGH: [Option<char>; 32] = [
    Some('\u{20ac}'),
    None,
    Some('\u{201a}'),
    Some('\u{0192}'),
    Some('\u{201e}'),
    Some('\u{2026}'),
    Some('\u{2020}'),
    Some('\u{2021}'),
    Some('\u{02c6}'),
    Some('\u{2030}'),
    Some('\u{0160}'),
    Some('\u{2039}'),
    Some('\u{0152}'),
    None,
    Some('\u{017d}'),
    None,
    None,
    Some('\u{2018}'),
    Some('\u{2019}'),
    Some('\u{201c}'),
    Some('\u{201d}'),
    Some('\u{2022}'),
    Some('\u{2013}'),
    Some('\u{2014}'),
    Some('\u{02dc}'),
    Some('\u{2122}'),
    Some('\u{0161}'),
    Some('\u{203a}'),
    Some('\u{0153}'),
    None,
    Some('\u{017e}'),
    Some('\u{0178}'),
];

/// The character byte `b` stands for in code page 1252, if any.
pub(crate) fn cp1252_char(b: u8) -> Option<char> {
    match b {
        0x80..=0x9f => CP1252_HIGH[usize::from(b - 0x80)],
        _ => Some(char::from(b)),
    }
}

/// The byte that stands for `c` in code page 1252, if any.
pub(crate) fn cp1252_byte(c: char) -> Option<u8> {
    match c as u32 {
        n @ (0..=0x7f | 0xa0..=0xff) => Some(n as u8),
        _ => CP1252_HIGH
            .iter()
            .position(|&m| m == Some(c))
            .map(|at| 0x80 + at as u8),
    }
}

/// A character as Python escapes it.
pub(crate) fn escaped(c: char) -> String {
    match c as u32 {
        n if n < 0x100 => format!("\\x{n:02x}"),
        n if n < 0x10000 => format!("\\u{n:04x}"),
        n => format!("\\U{n:08x}"),
    }
}

/// `s` encoded as `unicode_escape`: printable ASCII as it is, everything
/// else (and the backslash) escaped.
pub(crate) fn unicode_escape(s: &str) -> Vec<u8> {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            ' '..='~' => out.push(c),
            _ => out.push_str(&escaped(c)),
        }
    }
    out.into_bytes()
}

/// `b` decoded as `unicode_escape`: each byte its Latin-1 character, and
/// Python's escapes read; `Err` says what is wrong with a bad one.
pub(crate) fn unicode_unescape(b: &[u8]) -> Result<String, String> {
    let mut out = String::with_capacity(b.len());
    let mut at = 0;
    let hex = |digits: &[u8]| -> Option<u32> {
        std::str::from_utf8(digits)
            .ok()
            .and_then(|d| u32::from_str_radix(d, 16).ok())
    };
    while at < b.len() {
        let c = b[at];
        if c != b'\\' {
            out.push(char::from(c));
            at += 1;
            continue;
        }
        let Some(&next) = b.get(at + 1) else {
            return Err(format!("\\ at end of string (position {at})"));
        };
        at += 2;
        match next {
            b'\n' => {}
            b'\\' => out.push('\\'),
            b'\'' => out.push('\''),
            b'"' => out.push('"'),
            b'a' => out.push('\u{7}'),
            b'b' => out.push('\u{8}'),
            b'f' => out.push('\u{c}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'v' => out.push('\u{b}'),
            b'0'..=b'7' => {
                let mut n = u32::from(next - b'0');
                for _ in 0..2 {
                    match b.get(at) {
                        Some(&d @ b'0'..=b'7') => {
                            n = n * 8 + u32::from(d - b'0');
                            at += 1;
                        }
                        _ => break,
                    }
                }
                out.push(char::from_u32(n).unwrap_or('\u{fffd}'));
            }
            b'x' | b'u' | b'U' => {
                let width = match next {
                    b'x' => 2,
                    b'u' => 4,
                    _ => 8,
                };
                let code = b.get(at..at + width).and_then(hex).and_then(char::from_u32);
                let Some(code) = code else {
                    return Err(format!(
                        "truncated \\{}{} escape (position {})",
                        char::from(next),
                        "X".repeat(width),
                        at - 2
                    ));
                };
                out.push(code);
                at += width;
            }
            other => {
                out.push('\\');
                out.push(char::from(other));
            }
        }
    }
    Ok(out)
}
