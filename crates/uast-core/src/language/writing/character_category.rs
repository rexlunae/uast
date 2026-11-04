use serde::{Deserialize, Serialize};
use unicode_general_category::{GeneralCategory, get_general_category};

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
    /// Both checkpoints under `/tank/share/models` spell their classes as
    /// Unicode general categories — `\p{L}`, `\p{M}`, `\p{N}`, `\p{P}`,
    /// `\p{S}` — so the category comes from Unicode's own table rather than
    /// from a range list written out here.
    ///
    /// The order is the grammar's own. Marks come first, because a mark belongs
    /// to the run it attaches to. A letter then takes its script's class, because
    /// Han and kana are letters that the pre-tokenizer isolates into runs of
    /// their own, while a kana or Han punctuation mark keeps its punctuation
    /// category.
    ///
    /// Returns [`None`] for a character with no writing-system role:
    /// separators (white space included), control codes, format characters,
    /// private-use scalars, surrogates, and unassigned scalars.
    pub fn of(character: char) -> Option<Self> {
        Some(match get_general_category(character) {
            GeneralCategory::NonspacingMark
            | GeneralCategory::SpacingMark
            | GeneralCategory::EnclosingMark => Self::Diacritic,
            GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter => match WritingSystem::of(character) {
                Some(WritingSystem::Han) => Self::Logogram,
                Some(WritingSystem::Hiragana | WritingSystem::Katakana) => Self::Syllabogram,
                _ => Self::Letter,
            },
            GeneralCategory::DecimalNumber
            | GeneralCategory::LetterNumber
            | GeneralCategory::OtherNumber => Self::Digit,
            GeneralCategory::ConnectorPunctuation
            | GeneralCategory::DashPunctuation
            | GeneralCategory::OpenPunctuation
            | GeneralCategory::ClosePunctuation
            | GeneralCategory::InitialPunctuation
            | GeneralCategory::FinalPunctuation
            | GeneralCategory::OtherPunctuation => Self::Punctuation,
            GeneralCategory::MathSymbol
            | GeneralCategory::CurrencySymbol
            | GeneralCategory::ModifierSymbol
            | GeneralCategory::OtherSymbol => Self::Symbol,
            GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator
            | GeneralCategory::SpaceSeparator
            | GeneralCategory::Control
            | GeneralCategory::Format
            | GeneralCategory::Surrogate
            | GeneralCategory::PrivateUse
            | GeneralCategory::Unassigned => return None,
            // The enum is non-exhaustive, so a category added by a later
            // Unicode version lands here until it is given a role.
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::CharacterCategory;

    #[test]
    fn classes_are_the_ones_the_model_pre_tokenizers_name() {
        // \p{L}
        assert_eq!(CharacterCategory::of('a'), Some(CharacterCategory::Letter));
        assert_eq!(CharacterCategory::of('ñ'), Some(CharacterCategory::Letter));
        assert_eq!(CharacterCategory::of('ж'), Some(CharacterCategory::Letter));
        // \p{N}
        assert_eq!(CharacterCategory::of('7'), Some(CharacterCategory::Digit));
        // Arabic-indic digit one.
        assert_eq!(CharacterCategory::of('١'), Some(CharacterCategory::Digit));
        // \p{M}, whichever script the mark belongs to.
        assert_eq!(
            CharacterCategory::of('\u{0301}'),
            Some(CharacterCategory::Diacritic)
        );
        assert_eq!(
            CharacterCategory::of('\u{094D}'),
            Some(CharacterCategory::Diacritic)
        );
        assert_eq!(
            CharacterCategory::of('\u{064E}'),
            Some(CharacterCategory::Diacritic)
        );
        assert_eq!(
            CharacterCategory::of('\u{3099}'),
            Some(CharacterCategory::Diacritic)
        );
    }

    #[test]
    fn punctuation_is_punctuation_in_every_script() {
        // The punctuation half of the ASCII run the pre-tokenizers spell as one
        // class.
        for character in [
            '!', '"', '#', '%', '&', '\'', '(', ')', '*', ',', '-', '.', '/', ':', ';', '?', '@',
            '[', '\\', ']', '_', '{', '}',
        ] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Punctuation),
                "{character:?}"
            );
        }
        // \p{P} beyond ASCII: an ideographic full stop and comma, and a
        // fullwidth exclamation mark.
        for character in ['。', '、', '！'] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Punctuation),
                "{character:?}"
            );
        }
    }

    #[test]
    fn symbols_are_symbols_in_every_script() {
        // \p{S}: the symbol half of the same ASCII run, then the euro sign, an
        // arrow, and the two characters both checkpoints use to decorate special
        // token names — U+2581 the space marker and U+FF5C the delimiter, which
        // Unicode classes as a math symbol.
        for character in [
            '$', '+', '<', '=', '>', '^', '`', '|', '~', '€', '→', '▁', '｜',
        ] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Symbol),
                "{character:?}"
            );
        }
    }

    #[test]
    fn the_cjk_split_classes_are_named_for_letters_only() {
        // `一-龥` is Han: a letter, but isolated into its own tokens.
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
        // The kana middle dot sits inside the kana block and is punctuation.
        assert_eq!(
            CharacterCategory::of('・'),
            Some(CharacterCategory::Punctuation)
        );
    }

    #[test]
    fn characters_without_a_writing_role_have_no_category() {
        assert_eq!(CharacterCategory::of(' '), None);
        assert_eq!(CharacterCategory::of('\n'), None);
        // U+0007 BELL is a control code, silent and non-printing.
        assert_eq!(CharacterCategory::of('\u{0007}'), None);
    }
}
