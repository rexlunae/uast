//! The roles of a format placeholder's tree.

use crate::role::Role;

/// What a part of a `printf` or `{}` format placeholder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FormatRole {
    /// The whole placeholder.
    Placeholder,
    /// `printf`'s `%`.
    Introducer,
    /// `%%`, `{{` or `}}`.
    Escape,
    /// `printf`'s `(name)`.
    Key,
    /// `printf`'s flags (`-`, `+`, `#`, `0`, `'`).
    Flags,
    /// `printf`'s width.
    Width,
    /// `printf`'s `.precision`.
    Precision,
    /// `printf`'s length modifier (`l`, `hh`, ...).
    Length,
    /// `printf`'s conversion letter, or a `{}` field's `!r`, `!s` or `!a`.
    Conversion,
    /// A `{}` field's `{`.
    Open,
    /// A `{}` field's name or index.
    Field,
    /// A `{}` field's `:spec`.
    Spec,
    /// A `{}` field's `}`.
    Close,
}

impl Role for FormatRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::Placeholder => "placeholder",
            Self::Introducer => "introducer",
            Self::Escape => "escape",
            Self::Key => "key",
            Self::Flags => "flags",
            Self::Width => "width",
            Self::Precision => "precision",
            Self::Length => "length",
            Self::Conversion => "conversion",
            Self::Open => "open",
            Self::Field => "field",
            Self::Spec => "spec",
            Self::Close => "close",
        }
    }
}
