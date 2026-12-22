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
    /// Whether a trailing matrix period is absorbed when it immediately follows
    /// a direct quotation ending in `?` or `!` (for example English
    /// `Child says "is house big?"` vs Spanish `Ella preguntó: «¿Vienes?».`).
    #[serde(default)]
    pub absorbs_period_after_quoted_terminal: bool,
    /// Whether an adverbial subordinate clause introduced by a subordinating
    /// `mark` (`weil`, `wenn`, `falls`) is set off from its matrix clause by a
    /// comma (required in German: `Das Haus ist groß, weil ...`).
    #[serde(default)]
    pub separates_subordinate_clauses_with_comma: bool,
    /// Optional script-specific word-divider punctuation treated as whitespace
    /// during sentence tokenization (for example Old Persian `𐏐`, U+103D0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word_separator: Option<char>,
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
            absorbs_period_after_quoted_terminal: false,
            separates_subordinate_clauses_with_comma: false,
            word_separator: None,
        }
    }

    /// Words run together, no letter case.
    pub fn unspaced() -> Self {
        Self {
            spacing: Spacing::None,
            cased: false,
            absorbs_period_after_quoted_terminal: false,
            separates_subordinate_clauses_with_comma: false,
            word_separator: None,
        }
    }

    /// Marks this orthography as absorbing a trailing matrix period after a
    /// direct quotation that already ends in `?` or `!`.
    pub fn absorbing_period_after_quoted_terminal(mut self) -> Self {
        self.absorbs_period_after_quoted_terminal = true;
        self
    }

    /// Marks this orthography as separating marked adverbial subordinate
    /// clauses from their matrix clause with a comma.
    pub fn separating_subordinate_clauses_with_comma(mut self) -> Self {
        self.separates_subordinate_clauses_with_comma = true;
        self
    }

    /// Sets a script-native word-divider character treated as a word boundary
    /// when reading sentences (for example Old Persian `𐏐`).
    pub fn with_word_separator(mut self, separator: char) -> Self {
        self.word_separator = Some(separator);
        self
    }

    /// Whether `token` consists solely of this orthography's word separator.
    pub fn is_word_separator(&self, token: &str) -> bool {
        self.word_separator
            .is_some_and(|sep| !token.is_empty() && token.chars().all(|ch| ch == sep))
    }

    /// Whether a space is written between two words.
    pub fn separates(&self) -> bool {
        self.spacing == Spacing::Space
    }
}
