use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// The common code-point ranges of each script.
const RANGES: &[(u32, u32, WritingSystem)] = &[
    (0x0041, 0x005A, WritingSystem::Latin),
    (0x0061, 0x007A, WritingSystem::Latin),
    (0x00C0, 0x00D6, WritingSystem::Latin),
    (0x00D8, 0x00F6, WritingSystem::Latin),
    (0x00F8, 0x024F, WritingSystem::Latin),
    (0x1E00, 0x1EFF, WritingSystem::Latin),
    (0x0370, 0x03FF, WritingSystem::Greek),
    (0x1F00, 0x1FFF, WritingSystem::Greek),
    (0x0400, 0x04FF, WritingSystem::Cyrillic),
    (0x2DE0, 0x2DFF, WritingSystem::Cyrillic),
    (0xA640, 0xA69F, WritingSystem::Cyrillic),
    (0x0530, 0x058F, WritingSystem::Armenian),
    (0x0590, 0x05FF, WritingSystem::Hebrew),
    (0x0600, 0x06FF, WritingSystem::Arabic),
    (0x0900, 0x097F, WritingSystem::Devanagari),
    (0x0E00, 0x0E7F, WritingSystem::Thai),
    (0x10A0, 0x10FF, WritingSystem::Georgian),
    (0x1100, 0x11FF, WritingSystem::Hangul),
    (0x1200, 0x137F, WritingSystem::Ethiopic),
    (0x13A0, 0x13FF, WritingSystem::Cherokee),
    (0x2E80, 0x2FDF, WritingSystem::Han),
    (0x3040, 0x309F, WritingSystem::Hiragana),
    (0x30A0, 0x30FF, WritingSystem::Katakana),
    (0x3130, 0x318F, WritingSystem::Hangul),
    (0x3400, 0x4DBF, WritingSystem::Han),
    (0x4E00, 0x9FFF, WritingSystem::Han),
    (0xAC00, 0xD7AF, WritingSystem::Hangul),
    (0xF900, 0xFAFF, WritingSystem::Han),
];

/// A writing system: the script a text is written in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WritingSystem {
    Latin,
    Greek,
    Cyrillic,
    Armenian,
    Georgian,
    Arabic,
    Hebrew,
    Devanagari,
    Thai,
    Han,
    Hiragana,
    Katakana,
    Hangul,
    Ethiopic,
    Cherokee,
    Other(String),
}

impl WritingSystem {
    /// Classifies a character into the writing system whose ranges cover
    /// it. Classification is approximate: any character inside a listed
    /// range counts as that script, including script-internal punctuation
    /// and combining marks; characters outside every range classify as
    /// [`None`](None).
    pub fn of(character: char) -> Option<Self> {
        let code = character as u32;

        let (_, _, system) = RANGES
            .iter()
            .find(|(start, end, _)| code >= *start && code <= *end)?;
        Some(system.clone())
    }

    /// Classifies a grapheme cluster: from its base scalar, falling back to
    /// the first scalar of its canonical (NFC) form when canonical
    /// equivalence changes the leading scalar, as with the Kelvin sign
    /// canonicalizing to `K`.
    pub fn of_grapheme(cluster: &str) -> Option<Self> {
        Self::of(cluster.chars().next()?).or_else(|| cluster.nfc().next().and_then(Self::of))
    }
}

#[cfg(test)]
mod tests {
    use super::WritingSystem;

    #[test]
    fn classification_covers_the_major_scripts() {
        assert_eq!(WritingSystem::of('a'), Some(WritingSystem::Latin));
        assert_eq!(WritingSystem::of('ñ'), Some(WritingSystem::Latin));
        assert_eq!(WritingSystem::of('\u{1EBF}'), Some(WritingSystem::Latin));
        assert_eq!(WritingSystem::of('\u{1F00}'), Some(WritingSystem::Greek));
        assert_eq!(WritingSystem::of('\u{A640}'), Some(WritingSystem::Cyrillic));
        assert_eq!(WritingSystem::of('Ω'), Some(WritingSystem::Greek));
        assert_eq!(WritingSystem::of('ж'), Some(WritingSystem::Cyrillic));
        assert_eq!(WritingSystem::of('ب'), Some(WritingSystem::Arabic));
        assert_eq!(WritingSystem::of('ก'), Some(WritingSystem::Thai));
        assert_eq!(WritingSystem::of('あ'), Some(WritingSystem::Hiragana));
        assert_eq!(WritingSystem::of('ア'), Some(WritingSystem::Katakana));
        assert_eq!(WritingSystem::of('猫'), Some(WritingSystem::Han));
        assert_eq!(WritingSystem::of('한'), Some(WritingSystem::Hangul));
        assert_eq!(WritingSystem::of('ቀ'), Some(WritingSystem::Ethiopic));

        assert_eq!(
            WritingSystem::of_grapheme("\u{212A}"),
            Some(WritingSystem::Latin)
        );
        assert_eq!(
            WritingSystem::of_grapheme("n\u{0303}"),
            Some(WritingSystem::Latin)
        );
        assert_eq!(WritingSystem::of_grapheme("\u{10400}\u{05B0}"), None);
        assert_eq!(WritingSystem::of_grapheme("\u{0301}"), None);

        assert_eq!(WritingSystem::of(','), None);
        assert_eq!(WritingSystem::of('\u{0301}'), None);
        assert_eq!(WritingSystem::of(' '), None);
    }
}
