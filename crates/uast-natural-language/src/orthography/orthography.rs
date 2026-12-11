use serde::{Deserialize, Serialize};

use super::Spacing;

/// How each word of a sentence is written: set apart or run together, and
/// whether its first letter is capitalized.
///
/// Casing is a property of the script as well as of the language. A script
/// without case has nothing to capitalize -- 富士山 has no capital -- and a
/// language that normally capitalizes may nonetheless write a word lower case
/// on purpose, which the realizer should not undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Orthography {
    pub spacing: Spacing,
    /// Whether the script distinguishes letter case, so a sentence may open
    /// with a capital.
    pub cased: bool,
}

impl Default for Orthography {
    /// The convention the profiles that predate it had: words apart, a capital
    /// to open the sentence.
    fn default() -> Self {
        Self::spaced()
    }
}

impl Orthography {
    /// Words set apart, a sentence opened with a capital.
    pub fn spaced() -> Self {
        Self {
            spacing: Spacing::Space,
            cased: true,
        }
    }

    /// Words run together, no letter case.
    pub fn unspaced() -> Self {
        Self {
            spacing: Spacing::None,
            cased: false,
        }
    }

    /// Whether a space is written between two words.
    pub fn separates(&self) -> bool {
        self.spacing == Spacing::Space
    }
}
