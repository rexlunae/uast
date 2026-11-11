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
}

impl ErrorMode {
    /// The handler Python names `name`, when it is one of these.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "strict" => ErrorMode::Strict,
            "ignore" => ErrorMode::Ignore,
            "replace" => ErrorMode::Replace,
            _ => return None,
        })
    }
}
