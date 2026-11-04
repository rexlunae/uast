use serde::{Deserialize, Serialize};

use crate::language::writing::WritingSystem;

/// The role a character plays in its writing system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CharacterCategory {
    Letter,
    Digit,
    Punctuation,
    Symbol,
    Diacritic,
    /// A character of a syllabary, standing for a whole syllable.
    Syllabogram,
    /// A character standing for a word or morpheme, as in Han.
    Logogram,
    /// A category named by an inventory that this classifier does not derive.
    /// [`CharacterCategory::of`] never produces it.
    Other(String),
}

impl CharacterCategory {
    /// Classifies a character into the category the model pre-tokenizers name.
    ///
    /// Std speaks Unicode already, so the classes the checkpoints spell come
    /// straight from `char`: `is_alphabetic` is `\p{L}`, `is_numeric` is
    /// `\p{N}`, `is_whitespace` is the separator class, and `is_control` is
    /// `\p{Cc}`. Han and kana are decided before the letter class, because the
    /// pre-tokenizer isolates those scripts into runs of their own.
    ///
    /// Two limits are std's, not this classifier's. Std has no mark predicate,
    /// so [`Self::Diacritic`] is never derived here: a mark stays with its base
    /// character by segmenting grapheme clusters, which is what the text layer
    /// does, and the marks that carry std's `Alphabetic` property report as
    /// [`Self::Letter`]. Std has no punctuation predicate beyond ASCII, so ASCII
    /// punctuation is [`Self::Punctuation`] and every other character that is
    /// not a letter, a number, a separator, or a control is [`Self::Symbol`].
    ///
    /// Returns [`None`] for a character with no writing-system role: white
    /// space and control codes.
    pub fn of(character: char) -> Option<Self> {
        if character.is_whitespace() || character.is_control() {
            return None;
        }
        match WritingSystem::of(character) {
            Some(WritingSystem::Hiragana | WritingSystem::Katakana) => {
                return Some(Self::Syllabogram);
            }
            Some(WritingSystem::Han) => return Some(Self::Logogram),
            _ => {}
        }
        if character.is_alphabetic() {
            return Some(Self::Letter);
        }
        if character.is_numeric() {
            return Some(Self::Digit);
        }
        if character.is_ascii_punctuation() {
            return Some(Self::Punctuation);
        }

        Some(Self::Symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::CharacterCategory;

    #[test]
    fn classes_are_the_ones_the_model_pre_tokenizers_name() {
        // \p{L} is std's Alphabetic property.
        assert_eq!(CharacterCategory::of('a'), Some(CharacterCategory::Letter));
        assert_eq!(CharacterCategory::of('ñ'), Some(CharacterCategory::Letter));
        assert_eq!(CharacterCategory::of('ж'), Some(CharacterCategory::Letter));
        // \p{N} is std's Numeric property.
        assert_eq!(CharacterCategory::of('7'), Some(CharacterCategory::Digit));
        assert_eq!(
            CharacterCategory::of('\u{0661}'),
            Some(CharacterCategory::Digit)
        );
    }

    #[test]
    fn the_cjk_split_classes_are_named_before_the_letter_class() {
        // `一-龥` is Han: alphabetic, but isolated into its own tokens.
        for character in ['一', '龥', '猫', '漢'] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Logogram),
                "{character:?}"
            );
        }
        // `぀-ゟ` is Hiragana and `゠-ヿ` is Katakana.
        for character in ['ぁ', 'あ', 'ゟ', 'ァ', 'ア', 'ヿ'] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Syllabogram),
                "{character:?}"
            );
        }
    }

    #[test]
    fn ascii_punctuation_is_punctuation_and_the_rest_is_a_symbol() {
        // The run the pre-tokenizers spell as one class, as std reports it.
        for character in [
            '!', '"', '#', '$', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/', ':', ';',
            '<', '=', '>', '?', '@', '[', '\\', ']', '^', '_', '`', '{', '|', '}', '~',
        ] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Punctuation),
                "{character:?}"
            );
        }
        // Characters std has no punctuation class for are symbols.
        for character in ['\u{20AC}', '\u{2192}', '\u{2581}', '\u{FF5C}'] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Symbol),
                "{character:?}"
            );
        }
    }

    #[test]
    fn marks_are_not_classified_here() {
        // Std has no mark category: a mark is kept with its base by segmenting
        // grapheme clusters rather than classified on its own.
        assert_eq!(
            CharacterCategory::of('\u{0301}'),
            Some(CharacterCategory::Symbol)
        );
        // A mark that carries std's Alphabetic property reports as a letter.
        assert_eq!(
            CharacterCategory::of('\u{093F}'),
            Some(CharacterCategory::Letter)
        );
    }

    #[test]
    fn characters_without_a_writing_role_have_no_category() {
        assert_eq!(CharacterCategory::of(' '), None);
        assert_eq!(CharacterCategory::of('\n'), None);
        assert_eq!(CharacterCategory::of('\u{0007}'), None);
    }
}
