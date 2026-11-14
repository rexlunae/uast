//! The text encodings the library knows.

use crate::library::wide_error::WideError;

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
    /// UTF-8 after a byte-order mark (`utf-8-sig`).
    Utf8Sig,
    /// UTF-16 after a byte-order mark: little-endian when it writes, and
    /// as the mark says (little-endian without one) when it reads.
    Utf16,
    Utf16Le,
    Utf16Be,
    /// UTF-16 after a big-endian byte-order mark: a file read as
    /// [`Encoding::Utf16`] that began with one, so that its text encodes
    /// back to its bytes.
    Utf16BeMarked,
    /// UTF-32 after a byte-order mark, as [`Encoding::Utf16`] is.
    Utf32,
    /// UTF-32 after a big-endian byte-order mark, as
    /// [`Encoding::Utf16BeMarked`] is.
    Utf32BeMarked,
    Utf32Le,
    Utf32Be,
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
            "utf-8-sig" | "utf8-sig" => Encoding::Utf8Sig,
            "utf-16" | "utf16" | "u16" => Encoding::Utf16,
            "utf-16-le" | "utf-16le" => Encoding::Utf16Le,
            "utf-16-be" | "utf-16be" => Encoding::Utf16Be,
            "utf-32" | "utf32" | "u32" => Encoding::Utf32,
            "utf-32-le" | "utf-32le" => Encoding::Utf32Le,
            "utf-32-be" | "utf-32be" => Encoding::Utf32Be,
            _ => return None,
        })
    }

    /// The byte-order mark the encoding begins with, if any.
    pub(crate) fn mark(self) -> &'static [u8] {
        match self {
            Encoding::Utf8Sig => b"\xef\xbb\xbf",
            Encoding::Utf16 => b"\xff\xfe",
            Encoding::Utf16BeMarked => b"\xfe\xff",
            Encoding::Utf32 => b"\xff\xfe\x00\x00",
            Encoding::Utf32BeMarked => b"\x00\x00\xfe\xff",
            _ => b"",
        }
    }

    /// The encoding a text file read as `self` goes on in, for the bytes
    /// it was read from: one with a big-endian mark when they begin with
    /// one.
    pub(crate) fn as_read(self, bytes: &[u8]) -> Self {
        match self {
            Encoding::Utf16 if bytes.starts_with(b"\xfe\xff") => Encoding::Utf16BeMarked,
            Encoding::Utf32 if bytes.starts_with(b"\x00\x00\xfe\xff") => Encoding::Utf32BeMarked,
            // Bytes without a mark were read without one (UTF-16 and
            // UTF-32 as little-endian), and go on so.
            marked if !bytes.is_empty() && !bytes.starts_with(marked.mark()) => marked.unmarked(),
            other => other,
        }
    }

    /// This encoding without its byte-order mark: what it encodes text
    /// that does not begin the file in.
    pub(crate) fn unmarked(self) -> Self {
        match self {
            Encoding::Utf8Sig => Encoding::Utf8,
            Encoding::Utf16 => Encoding::Utf16Le,
            Encoding::Utf16BeMarked => Encoding::Utf16Be,
            Encoding::Utf32 => Encoding::Utf32Le,
            Encoding::Utf32BeMarked => Encoding::Utf32Be,
            other => other,
        }
    }

    /// Whether this is one of the UTF-16 and UTF-32 encodings.
    pub(crate) fn is_wide(self) -> bool {
        matches!(
            self,
            Encoding::Utf16
                | Encoding::Utf16Le
                | Encoding::Utf16Be
                | Encoding::Utf16BeMarked
                | Encoding::Utf32
                | Encoding::Utf32Le
                | Encoding::Utf32Be
                | Encoding::Utf32BeMarked
        )
    }
}

/// `s` in a UTF-16 or UTF-32 `encoding`, which every character can be;
/// the unmarked ones begin with the byte-order mark.
pub(crate) fn wide_encode(s: &str, encoding: Encoding) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 2 + 4);
    out.extend(encoding.mark());
    let mut units = [0u16; 2];
    for c in s.chars() {
        match encoding {
            Encoding::Utf16 | Encoding::Utf16Le => {
                for u in c.encode_utf16(&mut units).iter() {
                    out.extend(u.to_le_bytes());
                }
            }
            Encoding::Utf16Be | Encoding::Utf16BeMarked => {
                for u in c.encode_utf16(&mut units).iter() {
                    out.extend(u.to_be_bytes());
                }
            }
            Encoding::Utf32Be | Encoding::Utf32BeMarked => out.extend((c as u32).to_be_bytes()),
            _ => out.extend((c as u32).to_le_bytes()),
        }
    }
    out
}

/// `b` in a UTF-16 or UTF-32 `encoding`, read a character or an error at a
/// time; the unmarked ones take a byte-order mark first and say which
/// codec they read with (`utf-16-le`, `utf-16-be`, ...).
pub(crate) fn wide_decode(
    b: &[u8],
    encoding: Encoding,
) -> (&'static str, Vec<Result<char, WideError>>) {
    let (wide32, mut big, mut at) = match encoding {
        Encoding::Utf16Le => (false, false, 0),
        Encoding::Utf16Be => (false, true, 0),
        Encoding::Utf32Le => (true, false, 0),
        Encoding::Utf32Be => (true, true, 0),
        Encoding::Utf32 | Encoding::Utf32BeMarked => (true, false, 0),
        _ => (false, false, 0),
    };
    if matches!(encoding, Encoding::Utf16 | Encoding::Utf16BeMarked) {
        if b.starts_with(&[0xff, 0xfe]) {
            at = 2;
        } else if b.starts_with(&[0xfe, 0xff]) {
            (big, at) = (true, 2);
        }
    } else if matches!(encoding, Encoding::Utf32 | Encoding::Utf32BeMarked) {
        if b.starts_with(&[0xff, 0xfe, 0, 0]) {
            at = 4;
        } else if b.starts_with(&[0, 0, 0xfe, 0xff]) {
            (big, at) = (true, 4);
        }
    }
    let name = match (wide32, big) {
        (false, false) => "utf-16-le",
        (false, true) => "utf-16-be",
        (true, false) => "utf-32-le",
        (true, true) => "utf-32-be",
    };
    let width = if wide32 { 4 } else { 2 };
    let unit = |at: usize| -> u32 {
        let bytes = &b[at..at + width];
        match (wide32, big) {
            (false, false) => u32::from(u16::from_le_bytes([bytes[0], bytes[1]])),
            (false, true) => u32::from(u16::from_be_bytes([bytes[0], bytes[1]])),
            (true, false) => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            (true, true) => u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        }
    };
    let mut out = Vec::with_capacity(b.len() / width);
    while at < b.len() {
        let error =
            |start: usize, end: usize, reason: &'static str| Err(WideError { start, end, reason });
        if b.len() - at < width {
            out.push(error(at, b.len(), "truncated data"));
            break;
        }
        let u = unit(at);
        if wide32 {
            out.push(match char::from_u32(u) {
                Some(c) => Ok(c),
                None if (0xd800..0xe000).contains(&u) => error(
                    at,
                    at + 4,
                    "code point in surrogate code point range(0xd800, 0xe000)",
                ),
                None => error(at, at + 4, "code point not in range(0x110000)"),
            });
            at += 4;
            continue;
        }
        match u {
            0xd800..=0xdbff => {
                if b.len() - at < 4 {
                    out.push(error(at, b.len(), "unexpected end of data"));
                    break;
                }
                let low = unit(at + 2);
                if (0xdc00..=0xdfff).contains(&low) {
                    let c = 0x10000 + ((u - 0xd800) << 10) + (low - 0xdc00);
                    out.push(char::from_u32(c).ok_or(WideError {
                        start: at,
                        end: at + 4,
                        reason: "illegal encoding",
                    }));
                    at += 4;
                } else {
                    out.push(error(at, at + 2, "illegal UTF-16 surrogate"));
                    at += 2;
                }
            }
            0xdc00..=0xdfff => {
                out.push(error(at, at + 2, "illegal encoding"));
                at += 2;
            }
            _ => {
                out.push(char::from_u32(u).ok_or(WideError {
                    start: at,
                    end: at + 2,
                    reason: "illegal encoding",
                }));
                at += 2;
            }
        }
    }
    (name, out)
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
