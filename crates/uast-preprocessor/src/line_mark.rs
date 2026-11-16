//! A `#line` directive or line marker: where the lines after it say they
//! are.

use std::rc::Rc;

/// A `#line` directive or a GNU line marker (`# 12 "name"`) read: the
/// lines of `file` after the directive's first line, `line`, are numbered
/// from `presumed` on and named `name` (the file's own path while no mark
/// has named one), as `__LINE__`, `__FILE__` and the source-location
/// builtins give them ([cpp.line]). Counting from the directive's first
/// line, not its last, is clang's choice where a directive continues on
/// more lines (gcc counts from its last). Columns are not changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMark {
    /// The file the directive is in, an index into
    /// [`crate::Preprocessed::files`].
    pub file: u32,
    /// The directive's first physical line, from 1.
    pub line: u32,
    /// The number the line after it has.
    pub presumed: u32,
    /// The name the file has from then on, if a mark has named one.
    pub name: Option<Rc<str>>,
}

impl LineMark {
    /// The presumed line of physical line `line`, and the name a mark
    /// gave the file there (`None`: its own path), from the marks one
    /// reading of a file made, in the order read.
    pub fn presumed(marks: &[LineMark], line: u32) -> (u32, Option<Rc<str>>) {
        Self::moved(marks, line).unwrap_or((line, None))
    }

    /// As [`Self::presumed`], `None` when no mark comes before the line.
    /// The marks are scanned from the last, so lines read in order find
    /// theirs at once.
    pub fn moved(marks: &[LineMark], line: u32) -> Option<(u32, Option<Rc<str>>)> {
        let m = marks.iter().rev().find(|m| m.line < line)?;
        Some((m.presumed.wrapping_add(line - m.line - 1), m.name.clone()))
    }
}

/// The text a string literal's spelling (quotes included, no prefix)
/// stands for, its escapes decoded: simple, octal, hexadecimal and
/// universal ones. A byte that is not UTF-8 is replaced.
pub(crate) fn string_value(spelling: &str) -> String {
    let inner = spelling
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(spelling);
    let mut out: Vec<u8> = vec![];
    let bytes = inner.as_bytes();
    let mut i = 0;
    let push_char = |out: &mut Vec<u8>, c: char| {
        let mut buf = [0; 4];
        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
    };
    while i < bytes.len() {
        if bytes[i] != b'\\' || i + 1 == bytes.len() {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        let c = bytes[i + 1];
        i += 2;
        match c {
            b'n' => out.push(b'\n'),
            b't' => out.push(b'\t'),
            b'r' => out.push(b'\r'),
            b'a' => out.push(7),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'v' => out.push(11),
            b'0'..=b'7' => {
                let mut value = u32::from(c - b'0');
                let mut n = 1;
                while n < 3 && i < bytes.len() && (b'0'..=b'7').contains(&bytes[i]) {
                    value = value * 8 + u32::from(bytes[i] - b'0');
                    i += 1;
                    n += 1;
                }
                out.push(value as u8);
            }
            b'x' => {
                let mut value = 0u32;
                while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                    value = value.wrapping_mul(16) + char::from(bytes[i]).to_digit(16).unwrap_or(0);
                    i += 1;
                }
                out.push(value as u8);
            }
            b'u' | b'U' => {
                let digits = if c == b'u' { 4 } else { 8 };
                let end = (i + digits).min(bytes.len());
                let value = std::str::from_utf8(&bytes[i..end])
                    .ok()
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .and_then(char::from_u32)
                    .unwrap_or(char::REPLACEMENT_CHARACTER);
                push_char(&mut out, value);
                i = end;
            }
            // `\\`, `\"`, `\'`, `\?` and any other: the character itself.
            other => out.push(other),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
