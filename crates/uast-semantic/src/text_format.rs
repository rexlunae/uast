use serde::{Deserialize, Serialize};

/// Character encoding of a [`Run`](crate::TypeDefinition::Run), independent of
/// whether the run is NUL-terminated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextFormat {
    /// Arbitrary bytes with no character-encoding guarantee.
    #[default]
    RawBytes,
    /// Valid UTF-8 code units (Rust `&str`/`String`, Go `string`, Swift `String`).
    Utf8,
    /// UTF-16 code units (Java/C#/JS/TS `string`, Windows `wchar_t`).
    Utf16,
    /// UTF-32 Unicode scalar values.
    Utf32,
}
