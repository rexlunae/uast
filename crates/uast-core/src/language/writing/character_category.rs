use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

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
    /// `\p{Cc}`. The classes std has no predicate for are answered from the
    /// grapheme rules instead: a mark is a scalar that cannot begin a cluster of
    /// its own, and punctuation beyond ASCII is not derivable at all, so
    /// [`Self::Punctuation`] means std's ASCII punctuation class.
    ///
    /// The order is the grammar's own. Marks come first, because a mark belongs
    /// to the run it attaches to. The script split comes next and only for
    /// letters: Han and kana are `\p{L}` and the pre-tokenizer isolates those
    /// scripts into runs of their own, while a kana or Han punctuation mark
    /// stays punctuation.
    ///
    /// Returns [`None`] for a character with no writing-system role: white
    /// space and control codes.
    pub fn of(character: char) -> Option<Self> {
        if character.is_whitespace() || character.is_control() {
            return None;
        }
        if is_mark(character) {
            return Some(Self::Diacritic);
        }
        if character.is_alphabetic() {
            return Some(match WritingSystem::of(character) {
                Some(WritingSystem::Han) => Self::Logogram,
                Some(WritingSystem::Hiragana | WritingSystem::Katakana) => Self::Syllabogram,
                _ => Self::Letter,
            });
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

/// Whether `character` is a combining mark.
///
/// Unicode defines a mark as a scalar that extends the cluster before it, and
/// grapheme segmentation is exactly that rule, so the answer comes from probing
/// a cluster rather than from a table: a mark cannot start a cluster, so
/// `" "` followed by it stays one cluster, while any other scalar starts a
/// second.
fn is_mark(character: char) -> bool {
    let mut probe = String::with_capacity(8);
    probe.push(' ');
    probe.push(character);
    probe.graphemes(true).count() == 1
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
        // Arabic-indic digit one.
        assert_eq!(CharacterCategory::of('١'), Some(CharacterCategory::Digit));
    }

    #[test]
    fn the_cjk_split_classes_are_named_for_letters_only() {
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
        // The kana middle dot sits inside the kana block, and is punctuation.
        assert_eq!(CharacterCategory::of('・'), Some(CharacterCategory::Symbol));
    }

    #[test]
    fn a_mark_is_a_diacritic_whether_or_not_it_is_alphabetic() {
        // U+0301 COMBINING ACUTE ACCENT carries no alphabetic property.
        assert_eq!(
            CharacterCategory::of('\u{0301}'),
            Some(CharacterCategory::Diacritic)
        );
        // U+093F DEVANAGARI VOWEL SIGN I carries it, and is still a mark.
        assert_eq!(
            CharacterCategory::of('\u{093F}'),
            Some(CharacterCategory::Diacritic)
        );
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
        // Characters std has no punctuation class for are symbols: the euro sign,
        // an arrow, the space marker both checkpoints write inside special-token
        // names, and their fullwidth delimiter.
        for character in ['€', '→', '▁', '｜'] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Symbol),
                "{character:?}"
            );
        }
    }

    #[test]
    fn characters_without_a_writing_role_have_no_category() {
        assert_eq!(CharacterCategory::of(' '), None);
        assert_eq!(CharacterCategory::of('\n'), None);
        // U+0007 BELL is a control code, silent and non-printing.
        assert_eq!(CharacterCategory::of('\u{0007}'), None);
    }
}
