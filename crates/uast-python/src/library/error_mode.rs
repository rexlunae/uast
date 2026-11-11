//! What encoding and decoding do with what they cannot represent.

/// Python's `errors=` handler for encoding and decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ErrorMode {
    /// Raise a `UnicodeError`.
    Strict,
    /// Leave it out.
    Ignore,
    /// Put `?` (encoding) or U+FFFD (decoding) in its place.
    Replace,
    /// Put a Python escape in its place: `\xhh`, `\uXXXX` or `\UXXXXXXXX`
    /// for a character, `\xhh` for a byte.
    BackslashReplace,
    /// Put an XML character reference in its place (encoding only).
    XmlCharRefReplace,
}

impl ErrorMode {
    /// The handler Python names `name`, when it is one of these.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "strict" => ErrorMode::Strict,
            "ignore" => ErrorMode::Ignore,
            "replace" => ErrorMode::Replace,
            "backslashreplace" => ErrorMode::BackslashReplace,
            "xmlcharrefreplace" => ErrorMode::XmlCharRefReplace,
            _ => return None,
        })
    }
}
