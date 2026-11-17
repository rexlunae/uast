use serde::{Deserialize, Serialize};

/// What the text of a program is meant to be
/// ([`TextEncodings`](crate::TextEncodings)).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextEncoding {
    /// Well-formed UTF-8, where every source of the text is seen to be:
    /// `&str` in Rust.
    #[default]
    Utf8,
    /// Bytes that end at a zero and say nothing of their encoding:
    /// `&CStr` in Rust.
    Bytes,
}
