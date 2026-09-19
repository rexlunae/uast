use serde::{Deserialize, Serialize};

/// The role a sub-character component plays inside its character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComponentRole {
    /// The base the component attaches to, such as the `n` under `ñ`.
    Base,
    /// A mark attached to a base, such as an accent.
    Diacritic,
    /// A CJK radical (部首).
    Radical,
    /// A CJK stroke.
    Stroke,
    /// Characters merged into one glyph.
    Ligature,
    Other(String),
}
