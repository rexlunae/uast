use serde::{Deserialize, Serialize};

// The ASCII run the model pre-tokenizers spell as one class is
// `[!"#$%&'()*+,\-./:;<=>?@\[\\\]^_`{|}~]` in DeepSeek-V4.1 and `[^\s\p{L}\p{N}]+`
// in Qwen3 — both mixing the two Unicode categories that PUNCTUATION and
// SYMBOLS split apart below.

/// The punctuation half of that ASCII class.
const PUNCTUATION: &str = "!\"#%&'()*,-./:;?@[\\]_{}";

/// The symbol half of that ASCII class, including the backtick.
const SYMBOLS: &str = "$+<=>^`|~";

/// Non-ASCII punctuation, by block: Latin-1 marks, General Punctuation,
/// Supplemental Punctuation, CJK punctuation, and the fullwidth form of the
/// ASCII run — which is where U+FF5C `｜`, the delimiter around every
/// special token in both checkpoints, is classified.
const PUNCTUATION_BLOCKS: &[(u32, u32)] = &[
    (0x00A1, 0x00A1),
    (0x00A7, 0x00A7),
    (0x00AB, 0x00AB),
    (0x00B6, 0x00B7),
    (0x00BB, 0x00BB),
    (0x00BF, 0x00BF),
    (0x2010, 0x2027),
    (0x2030, 0x205E),
    (0x2E00, 0x2E7F),
    (0x3001, 0x303F),
    (0xFE10, 0xFE19),
    (0xFE30, 0xFE52),
    (0xFE54, 0xFE61),
    (0xFE68, 0xFE68),
    (0xFE6A, 0xFE6B),
    (0xFF01, 0xFF03),
    (0xFF05, 0xFF0A),
    (0xFF0C, 0xFF0F),
    (0xFF1A, 0xFF1B),
    (0xFF1F, 0xFF20),
    (0xFF3B, 0xFF3D),
    (0xFF3F, 0xFF3F),
    (0xFF5B, 0xFF65),
];

/// Non-ASCII symbols, by block. The block-element range carries U+2581 `▁`,
/// the space marker both checkpoints write inside special-token names, so that
/// marker is a symbol and never a letter.
const SYMBOL_BLOCKS: &[(u32, u32)] = &[
    (0x00A2, 0x00A6),
    (0x00A8, 0x00A9),
    (0x00AC, 0x00AC),
    (0x00AE, 0x00B1),
    (0x00B4, 0x00B4),
    (0x00B8, 0x00B8),
    (0x00D7, 0x00D7),
    (0x00F7, 0x00F7),
    (0x02B0, 0x02FF),
    (0x20A0, 0x20CF),
    (0x2100, 0x214F),
    (0x2190, 0x23FF),
    (0x2460, 0x24FF),
    (0x2500, 0x259F),
    (0x25A0, 0x27BF),
    (0x1F000, 0x1FAFF),
];

/// Combining marks: the `\p{M}` class the pre-tokenizers glue onto the
/// preceding word, spelled `[^\r\n\p{L}\p{M}]?[\p{L}\p{M}]+` in DeepSeek-V4.1
/// and left implicit in Qwen3, whose NFC normalizer composes away every mark
/// NFC can compose.
const MARKS: &[(u32, u32)] = &[
    (0x0300, 0x036F),
    (0x0483, 0x0489),
    (0x0591, 0x05C7),
    (0x0610, 0x061A),
    (0x064B, 0x065F),
    (0x0670, 0x0670),
    (0x06D6, 0x06DC),
    (0x06DF, 0x06E4),
    (0x06E7, 0x06E8),
    (0x06EA, 0x06ED),
    (0x0711, 0x0711),
    (0x0730, 0x074A),
    (0x07A6, 0x07B0),
    (0x0816, 0x082D),
    (0x0859, 0x085B),
    (0x08E3, 0x0903),
    (0x093A, 0x094F),
    (0x0951, 0x0957),
    (0x0962, 0x0963),
    (0x0981, 0x0983),
    (0x09BC, 0x09CD),
    (0x09D7, 0x09D7),
    (0x09E2, 0x09E3),
    (0x0A01, 0x0A03),
    (0x0A3C, 0x0A51),
    (0x0A70, 0x0A71),
    (0x0A81, 0x0A83),
    (0x0ABC, 0x0ACD),
    (0x0B01, 0x0B03),
    (0x0B3C, 0x0B4D),
    (0x0B82, 0x0B83),
    (0x0BBE, 0x0BCD),
    (0x0C00, 0x0C04),
    (0x0C3E, 0x0C56),
    (0x0C81, 0x0C83),
    (0x0CBC, 0x0CD6),
    (0x0D00, 0x0D03),
    (0x0D3B, 0x0D4D),
    (0x0D81, 0x0D83),
    (0x0DCA, 0x0DF3),
    (0x0E31, 0x0E31),
    (0x0E34, 0x0E3A),
    (0x0E47, 0x0E4E),
    (0x0EB1, 0x0EB1),
    (0x0EB4, 0x0EBC),
    (0x0EC8, 0x0ECD),
    (0x0F18, 0x0F19),
    (0x0F35, 0x0F35),
    (0x0F37, 0x0F37),
    (0x0F39, 0x0F39),
    (0x0F3E, 0x0F3F),
    (0x0F71, 0x0F84),
    (0x0F86, 0x0F87),
    (0x0F8D, 0x0FBC),
    (0x102B, 0x103E),
    (0x1056, 0x1059),
    (0x105E, 0x1060),
    (0x1062, 0x1064),
    (0x1067, 0x106D),
    (0x1071, 0x1074),
    (0x1082, 0x108D),
    (0x108F, 0x108F),
    (0x109A, 0x109D),
    (0x135D, 0x135F),
    (0x1712, 0x1714),
    (0x1732, 0x1734),
    (0x1752, 0x1753),
    (0x1772, 0x1773),
    (0x17B4, 0x17D3),
    (0x17DD, 0x17DD),
    (0x1A17, 0x1A1B),
    (0x1AB0, 0x1AFF),
    (0x1B00, 0x1B04),
    (0x1B34, 0x1B44),
    (0x1B6B, 0x1B73),
    (0x1DC0, 0x1DFF),
    (0x20D0, 0x20FF),
    (0x2CEF, 0x2CF1),
    (0x302A, 0x302F),
    (0x3099, 0x309A),
    (0xA66F, 0xA66F),
    (0xA674, 0xA67D),
    (0xA69E, 0xA69F),
    (0xA6F0, 0xA6F1),
    (0xA802, 0xA806),
    (0xA80B, 0xA80B),
    (0xA823, 0xA827),
    (0xA880, 0xA881),
    (0xA8B4, 0xA8C5),
    (0xA8E0, 0xA8F1),
    (0xA926, 0xA92D),
    (0xA947, 0xA953),
    (0xA980, 0xA983),
    (0xA9B3, 0xA9C0),
    (0xAA29, 0xAA36),
    (0xAA43, 0xAA43),
    (0xAA4C, 0xAA4D),
    (0xAA7B, 0xAA7D),
    (0xAAB0, 0xAAB0),
    (0xAAB2, 0xAAB4),
    (0xAAB7, 0xAAB8),
    (0xAABE, 0xAABF),
    (0xAAC1, 0xAAC1),
    (0xAAEB, 0xAAEF),
    (0xAAF5, 0xAAF6),
    (0xABE3, 0xABEA),
    (0xABEC, 0xABED),
    (0xFE20, 0xFE2F),
];

/// The Han blocks: `一-龥` is U+4E00–U+9FA5, the ideographs the
/// DeepSeek-V4.1 split rule names, plus the supplementary Han blocks Unicode
/// assigns to the same logographic class.
const LOGOGRAM_BLOCKS: &[(u32, u32)] = &[(0x3400, 0x4DBF), (0x4E00, 0x9FA5), (0xF900, 0xFAFF)];

/// The kana blocks: `぀-ゟ` is Hiragana U+3040–U+309F and `゠-ヿ` is Katakana
/// U+30A0–U+30FF, minus the prolonged-sound marks and iteration marks that the
/// [`MARKS`] table already claims.
const SYLLABOGRAM_BLOCKS: &[(u32, u32)] = &[(0x3041, 0x3096), (0x309D, 0x309F), (0x30A1, 0x30FF)];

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
    /// The order is the grammar's own. Combining marks are decided first,
    /// because a mark belongs to the run it attaches to. The CJK split classes
    /// come next, because Han and kana are alphabetic in Unicode but the
    /// tokenizer isolates them into runs of their own. Punctuation and symbols
    /// come last, because the models spell both as a single ASCII run.
    ///
    /// Returns [`None`] for a character with no writing-system role: white
    /// space, control codes, and scalars outside every table.
    pub fn of(character: char) -> Option<Self> {
        let code = character as u32;

        if in_any(code, MARKS) {
            return Some(Self::Diacritic);
        }
        if in_any(code, SYLLABOGRAM_BLOCKS) {
            return Some(Self::Syllabogram);
        }
        if in_any(code, LOGOGRAM_BLOCKS) {
            return Some(Self::Logogram);
        }
        if character.is_alphabetic() {
            return Some(Self::Letter);
        }
        if character.is_numeric() {
            return Some(Self::Digit);
        }
        if PUNCTUATION.contains(character) || in_any(code, PUNCTUATION_BLOCKS) {
            return Some(Self::Punctuation);
        }
        if SYMBOLS.contains(character) || in_any(code, SYMBOL_BLOCKS) {
            return Some(Self::Symbol);
        }

        None
    }
}

fn in_any(code: u32, ranges: &[(u32, u32)]) -> bool {
    ranges
        .iter()
        .any(|(start, end)| code >= *start && code <= *end)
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
        assert_eq!(
            CharacterCategory::of('\u{0661}'),
            Some(CharacterCategory::Digit)
        );
        // \p{M}: the class that glues onto the preceding word.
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
    fn the_ascii_run_is_split_into_punctuation_and_symbols() {
        for character in [
            '!', '"', '#', '%', '&', '\'', '(', ')', '*', ',', '-', '.', '/',
        ] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Punctuation),
                "{character:?}"
            );
        }
        for character in [':', ';', '?', '@', '[', '\\', ']', '_', '{', '}'] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Punctuation),
                "{character:?}"
            );
        }
        for character in ['$', '+', '<', '=', '>', '^', '`', '|', '~'] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Symbol),
                "{character:?}"
            );
        }
    }

    #[test]
    fn the_cjk_split_classes_are_named_before_the_letter_class() {
        // Han, spelled `一-龥` by the DeepSeek-V4.1 split rule.
        for character in ['一', '龥', '猫', '漢'] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Logogram),
                "{character:?}"
            );
        }
        // Hiragana `぀-ゟ` and Katakana `゠-ヿ`.
        for character in ['ぁ', 'あ', 'ゟ', 'ァ', 'ア', 'ヿ'] {
            assert_eq!(
                CharacterCategory::of(character),
                Some(CharacterCategory::Syllabogram),
                "{character:?}"
            );
        }
    }

    #[test]
    fn characters_without_a_writing_role_have_no_category() {
        assert_eq!(CharacterCategory::of(' '), None);
        assert_eq!(CharacterCategory::of('\n'), None);
        assert_eq!(CharacterCategory::of('\u{0007}'), None);
    }

    #[test]
    fn the_decorative_characters_of_the_special_tokens_are_classified() {
        // U+2581 is the space marker both checkpoints write inside special
        // token names; U+FF5C is the delimiter around them.
        assert_eq!(
            CharacterCategory::of('\u{2581}'),
            Some(CharacterCategory::Symbol)
        );
        assert_eq!(
            CharacterCategory::of('\u{FF5C}'),
            Some(CharacterCategory::Punctuation)
        );
    }
}
