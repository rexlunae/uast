//! Decodes the text of a STEP string.

/// The text a STEP string literal spells, from the bytes between its
/// apostrophes: `''` is an apostrophe, `\\` a backslash, `\S\c` the
/// character 128 above `c` in the current ISO 8859 page, `\P?\` chooses the
/// page, `\N\` a line break, `\X\hh` one ISO 8859-1 character, and `\X2\…\X0\` and `\X4\…\X0\`
/// runs of UCS-2 and UCS-4 code points in hexadecimal. Bytes outside ASCII
/// are read as UTF-8, which the third edition allows. `None` when an
/// escape is not one of these, or when `\S\` falls in a page other than A
/// (ISO 8859-1), whose upper halves are not decoded here, so that no wrong
/// text is returned.
pub(crate) fn decode(raw: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(raw).ok()?;
    if !text.contains(['\\', '\'']) {
        return Some(text.to_string());
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let mut page = b'A';
    let hex = |slice: &[u8]| -> Option<u32> {
        u32::from_str_radix(std::str::from_utf8(slice).ok()?, 16).ok()
    };
    while at < bytes.len() {
        match bytes[at] {
            b'\'' => {
                if bytes.get(at + 1) != Some(&b'\'') {
                    return None;
                }
                out.push('\'');
                at += 2;
            }
            b'\\' => {
                let rest = &bytes[at..];
                if rest.starts_with(b"\\\\") {
                    out.push('\\');
                    at += 2;
                } else if rest.starts_with(b"\\S\\") && rest.len() >= 4 {
                    // Page A, ISO 8859-1, is the default and the only one
                    // whose upper half is Latin-1, so it is read as Latin-1.
                    if page != b'A' {
                        return None;
                    }
                    out.push(char::from(rest[3].checked_add(128)?));
                    at += 4;
                } else if rest.starts_with(b"\\P") && rest.get(3) == Some(&b'\\') {
                    if !matches!(rest[2], b'A'..=b'I') {
                        return None;
                    }
                    page = rest[2];
                    at += 4;
                } else if rest.starts_with(b"\\X\\") && rest.len() >= 5 {
                    out.push(char::from_u32(hex(&rest[3..5])?)?);
                    at += 5;
                } else if rest.starts_with(b"\\X2\\") || rest.starts_with(b"\\X4\\") {
                    let width = if rest[2] == b'2' { 4 } else { 8 };
                    let end = rest.windows(4).position(|w| w == b"\\X0\\")?;
                    let digits = &rest[4..end];
                    if digits.len() % width != 0 {
                        return None;
                    }
                    let units: Vec<u32> = digits.chunks(width).map(hex).collect::<Option<_>>()?;
                    if width == 4 {
                        let units: Vec<u16> = units.into_iter().map(|u| u as u16).collect();
                        out.push_str(&String::from_utf16(&units).ok()?);
                    } else {
                        for unit in units {
                            out.push(char::from_u32(unit)?);
                        }
                    }
                    at += end + 4;
                } else if rest.starts_with(b"\\N\\") {
                    out.push('\n');
                    at += 3;
                } else {
                    return None;
                }
            }
            _ => {
                let c = text[at..].chars().next()?;
                out.push(c);
                at += c.len_utf8();
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn escapes_decode() {
        assert_eq!(decode(b"plain").as_deref(), Some("plain"));
        assert_eq!(decode(b"it''s").as_deref(), Some("it's"));
        assert_eq!(decode(b"a\\\\b").as_deref(), Some("a\\b"));
        assert_eq!(decode(b"\\S\\D").as_deref(), Some("Ä"));
        assert_eq!(decode(b"\\X\\E9t\\X\\E9").as_deref(), Some("été"));
        assert_eq!(decode(b"\\X2\\00E9030A\\X0\\").as_deref(), Some("é\u{30A}"));
        assert_eq!(decode(b"\\X4\\0001F600\\X0\\").as_deref(), Some("😀"));
        assert_eq!(decode(b"caf\xc3\xa9").as_deref(), Some("café"));
        assert_eq!(decode(b"a\\N\\b").as_deref(), Some("a\nb"));
        assert_eq!(decode(b"\\PA\\\\S\\D").as_deref(), Some("Ä"));
        // Page B, ISO 8859-2, puts other letters there.
        assert_eq!(decode(b"\\PB\\\\S\\D"), None);
        assert_eq!(decode(b"\\PB\\ok").as_deref(), Some("ok"));
        assert_eq!(decode(b"\\Q\\"), None);
        assert_eq!(decode(b"\\X2\\00E\\X0\\"), None);
    }
}
