//! What a run of bytes in a STEP file is.

use uast_core::TokenKind;

/// The kind of one lexeme of ISO 10303-21.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepLexemeKind {
    /// Spaces, tabs and line ends.
    Space,
    /// `/* … */`.
    Comment,
    /// A standard keyword, `CARTESIAN_POINT`, a user-defined one, `!MY_THING`,
    /// or one of the special tokens `ISO-10303-21` and `END-ISO-10303-21`.
    Keyword,
    /// `#12`: an entity instance name.
    InstanceName,
    /// `#NAME` or `@NAME`, a constant, or `@12`, a value instance name.
    OtherName,
    /// `12`, `-3`.
    Integer,
    /// `1.`, `-2.5E-3`.
    Real,
    /// `'text'`, with `''` for an apostrophe and backslash escapes.
    String,
    /// `.UNSPECIFIED.`, `.T.`.
    Enumeration,
    /// `"0FF"`: hexadecimal bits.
    Binary,
    /// `<uri>`: a resource, in the reference and anchor sections.
    Resource,
    /// `$`: an omitted parameter.
    Omitted,
    /// `*`: a parameter a supertype's rule derives.
    Derived,
    /// `(`.
    Open,
    /// `)`.
    Close,
    /// `,`.
    Comma,
    /// `=`.
    Equals,
    /// `;`.
    Semicolon,
}

impl StepLexemeKind {
    /// The token kind a lexeme of this kind is written as.
    pub(crate) fn token_kind(self) -> TokenKind {
        match self {
            Self::Space => TokenKind::Whitespace,
            Self::Comment => TokenKind::Comment,
            Self::Keyword | Self::Enumeration => TokenKind::Word,
            Self::Integer | Self::Real => TokenKind::Number,
            Self::Omitted
            | Self::Derived
            | Self::Open
            | Self::Close
            | Self::Comma
            | Self::Equals
            | Self::Semicolon => TokenKind::Symbol,
            Self::InstanceName | Self::OtherName | Self::String | Self::Binary | Self::Resource => {
                TokenKind::Other
            }
        }
    }

    /// Whether a lexeme of this kind is trivia between the ones that matter.
    pub(crate) fn is_trivia(self) -> bool {
        matches!(self, Self::Space | Self::Comment)
    }
}
