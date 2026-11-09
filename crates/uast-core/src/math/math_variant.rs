//! The style a mathematical letter or digit is written in.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The style a mathematical letter or digit is written in.
///
/// Unicode encodes most of these as separate characters (`𝑥`, `ℝ`, `𝐯`), and in a
/// formula the style is part of the meaning: `ℝ` is the reals and `R` is a variable.
/// The names are MathML's `mathvariant` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MathVariant {
    /// Upright, as text is.
    #[serde(rename = "normal")]
    Normal,
    /// Bold upright.
    #[serde(rename = "bold")]
    Bold,
    /// Italic, the default for a one-letter identifier.
    #[serde(rename = "italic")]
    Italic,
    /// Bold italic.
    #[serde(rename = "bold-italic")]
    BoldItalic,
    /// Blackboard bold: number sets.
    #[serde(rename = "double-struck")]
    DoubleStruck,
    /// Bold Fraktur.
    #[serde(rename = "bold-fraktur")]
    BoldFraktur,
    /// Script (calligraphic).
    #[serde(rename = "script")]
    Script,
    /// Bold script.
    #[serde(rename = "bold-script")]
    BoldScript,
    /// Fraktur.
    #[serde(rename = "fraktur")]
    Fraktur,
    /// Sans-serif upright.
    #[serde(rename = "sans-serif")]
    SansSerif,
    /// Sans-serif bold.
    #[serde(rename = "bold-sans-serif")]
    BoldSansSerif,
    /// Sans-serif italic.
    #[serde(rename = "sans-serif-italic")]
    SansSerifItalic,
    /// Sans-serif bold italic.
    #[serde(rename = "sans-serif-bold-italic")]
    SansSerifBoldItalic,
    /// Monospace.
    #[serde(rename = "monospace")]
    Monospace,
}

impl MathVariant {
    /// Every value, in declaration order.
    pub const ALL: [Self; 14] = [
        Self::Normal,
        Self::Bold,
        Self::Italic,
        Self::BoldItalic,
        Self::DoubleStruck,
        Self::BoldFraktur,
        Self::Script,
        Self::BoldScript,
        Self::Fraktur,
        Self::SansSerif,
        Self::BoldSansSerif,
        Self::SansSerifItalic,
        Self::SansSerifBoldItalic,
        Self::Monospace,
    ];

    /// The name written in an attribute (MathML's spelling where MathML has one).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::BoldItalic => "bold-italic",
            Self::DoubleStruck => "double-struck",
            Self::BoldFraktur => "bold-fraktur",
            Self::Script => "script",
            Self::BoldScript => "bold-script",
            Self::Fraktur => "fraktur",
            Self::SansSerif => "sans-serif",
            Self::BoldSansSerif => "bold-sans-serif",
            Self::SansSerifItalic => "sans-serif-italic",
            Self::SansSerifBoldItalic => "sans-serif-bold-italic",
            Self::Monospace => "monospace",
        }
    }

    /// The value a name names, the inverse of `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.name() == name)
    }

    /// The plain character a mathematical alphanumeric symbol styles, and its
    /// style: `𝑥` is `('x', Italic)`, `ℝ` is `('R', DoubleStruck)`, `𝟎` is
    /// `('0', Bold)`. A character Unicode does not encode as a styled form is
    /// `None`, including a plain letter, whose style is a matter of convention.
    pub fn fold(character: char) -> Option<(char, Self)> {
        if let Some(&(base, variant, _)) = LETTERLIKE
            .iter()
            .find(|(_, _, styled)| *styled == character)
        {
            return Some((base, variant));
        }
        let code = character as u32;
        let (start, alphabet, variants): (u32, &[char], &[Self]) = match code {
            LATIN_START..LATIN_END => (LATIN_START, &LATIN, &LATIN_VARIANTS),
            GREEK_START..GREEK_END => (GREEK_START, &GREEK, &GREEK_VARIANTS),
            DIGIT_START..DIGIT_END => (DIGIT_START, &DIGITS, &DIGIT_VARIANTS),
            _ => return None,
        };
        let offset = (code - start) as usize;
        let base = alphabet[offset % alphabet.len()];
        let variant = variants[offset / alphabet.len()];
        // The letterlike holes in the Latin block are reserved code points:
        // the letter they would be lives in the Letterlike Symbols block.
        if LETTERLIKE
            .iter()
            .any(|&(hole, style, _)| hole == base && style == variant)
        {
            return None;
        }
        Some((base, variant))
    }

    /// The character Unicode encodes for `base` in this style, the inverse of
    /// [`MathVariant::fold`]. `Normal` and a base with no styled form are `None`.
    pub fn style(self, base: char) -> Option<char> {
        if let Some(&(_, _, styled)) = LETTERLIKE
            .iter()
            .find(|&&(letter, variant, _)| letter == base && variant == self)
        {
            return Some(styled);
        }
        for (start, alphabet, variants) in [
            (LATIN_START, &LATIN[..], &LATIN_VARIANTS[..]),
            (GREEK_START, &GREEK[..], &GREEK_VARIANTS[..]),
            (DIGIT_START, &DIGITS[..], &DIGIT_VARIANTS[..]),
        ] {
            let (Some(index), Some(row)) = (
                alphabet.iter().position(|&letter| letter == base),
                variants.iter().position(|&variant| variant == self),
            ) else {
                continue;
            };
            return char::from_u32(start + (row * alphabet.len() + index) as u32);
        }
        None
    }
}

const LATIN_START: u32 = 0x1D400;
const LATIN_END: u32 = LATIN_START + 52 * 13;
const GREEK_START: u32 = 0x1D6A8;
const GREEK_END: u32 = GREEK_START + 58 * 5;
const DIGIT_START: u32 = 0x1D7CE;
const DIGIT_END: u32 = DIGIT_START + 10 * 5;

/// The Latin alphabet in the order the Mathematical Alphanumeric Symbols block repeats it.
const LATIN: [char; 52] = [
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S',
    'T', 'U', 'V', 'W', 'X', 'Y', 'Z', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l',
    'm', 'n', 'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z',
];

const LATIN_VARIANTS: [MathVariant; 13] = [
    MathVariant::Bold,
    MathVariant::Italic,
    MathVariant::BoldItalic,
    MathVariant::Script,
    MathVariant::BoldScript,
    MathVariant::Fraktur,
    MathVariant::DoubleStruck,
    MathVariant::BoldFraktur,
    MathVariant::SansSerif,
    MathVariant::BoldSansSerif,
    MathVariant::SansSerifItalic,
    MathVariant::SansSerifBoldItalic,
    MathVariant::Monospace,
];

/// The Greek alphabet in the block's order: capitals with theta symbol in the
/// place of the reserved U+03A2, nabla, small letters, partial, and the variant forms.
const GREEK: [char; 58] = [
    'Α', 'Β', 'Γ', 'Δ', 'Ε', 'Ζ', 'Η', 'Θ', 'Ι', 'Κ', 'Λ', 'Μ', 'Ν', 'Ξ', 'Ο', 'Π', 'Ρ', 'ϴ', 'Σ',
    'Τ', 'Υ', 'Φ', 'Χ', 'Ψ', 'Ω', '∇', 'α', 'β', 'γ', 'δ', 'ε', 'ζ', 'η', 'θ', 'ι', 'κ', 'λ', 'μ',
    'ν', 'ξ', 'ο', 'π', 'ρ', 'ς', 'σ', 'τ', 'υ', 'φ', 'χ', 'ψ', 'ω', '∂', 'ϵ', 'ϑ', 'ϰ', 'ϕ', 'ϱ',
    'ϖ',
];

const GREEK_VARIANTS: [MathVariant; 5] = [
    MathVariant::Bold,
    MathVariant::Italic,
    MathVariant::BoldItalic,
    MathVariant::BoldSansSerif,
    MathVariant::SansSerifBoldItalic,
];

const DIGITS: [char; 10] = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'];

const DIGIT_VARIANTS: [MathVariant; 5] = [
    MathVariant::Bold,
    MathVariant::DoubleStruck,
    MathVariant::SansSerif,
    MathVariant::BoldSansSerif,
    MathVariant::Monospace,
];

/// Styled letters encoded outside the regular rows of the block: those in the
/// Letterlike Symbols block, which predates the mathematical block and whose
/// places in it are reserved, and the two bold digammas after the Greek rows.
const LETTERLIKE: [(char, MathVariant, char); 26] = [
    ('h', MathVariant::Italic, 'ℎ'),
    ('B', MathVariant::Script, 'ℬ'),
    ('E', MathVariant::Script, 'ℰ'),
    ('F', MathVariant::Script, 'ℱ'),
    ('H', MathVariant::Script, 'ℋ'),
    ('I', MathVariant::Script, 'ℐ'),
    ('L', MathVariant::Script, 'ℒ'),
    ('M', MathVariant::Script, 'ℳ'),
    ('R', MathVariant::Script, 'ℛ'),
    ('e', MathVariant::Script, 'ℯ'),
    ('g', MathVariant::Script, 'ℊ'),
    ('o', MathVariant::Script, 'ℴ'),
    ('C', MathVariant::Fraktur, 'ℭ'),
    ('H', MathVariant::Fraktur, 'ℌ'),
    ('I', MathVariant::Fraktur, 'ℑ'),
    ('R', MathVariant::Fraktur, 'ℜ'),
    ('Z', MathVariant::Fraktur, 'ℨ'),
    ('C', MathVariant::DoubleStruck, 'ℂ'),
    ('H', MathVariant::DoubleStruck, 'ℍ'),
    ('N', MathVariant::DoubleStruck, 'ℕ'),
    ('P', MathVariant::DoubleStruck, 'ℙ'),
    ('Q', MathVariant::DoubleStruck, 'ℚ'),
    ('R', MathVariant::DoubleStruck, 'ℝ'),
    ('Z', MathVariant::DoubleStruck, 'ℤ'),
    ('Ϝ', MathVariant::Bold, '𝟊'),
    ('ϝ', MathVariant::Bold, '𝟋'),
];

impl fmt::Display for MathVariant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::MathVariant;

    #[test]
    fn names_round_trip() {
        for value in MathVariant::ALL {
            assert_eq!(MathVariant::from_name(value.name()), Some(value));
            assert_eq!(value.to_string(), value.name());
            let json = serde_json::to_string(&value).expect("serialize");
            assert_eq!(json, format!("\"{}\"", value.name()));
        }
        assert_eq!(MathVariant::from_name("no-such-value"), None);
    }

    #[test]
    fn styled_letters_fold_to_their_base_and_back() {
        for (styled, base, variant) in [
            ('𝑥', 'x', MathVariant::Italic),
            ('ℎ', 'h', MathVariant::Italic),
            ('ℝ', 'R', MathVariant::DoubleStruck),
            ('𝔸', 'A', MathVariant::DoubleStruck),
            ('𝐯', 'v', MathVariant::Bold),
            ('𝒜', 'A', MathVariant::Script),
            ('𝔤', 'g', MathVariant::Fraktur),
            ('𝚣', 'z', MathVariant::Monospace),
            ('𝛼', 'α', MathVariant::Italic),
            ('𝛻', '∇', MathVariant::Italic),
            ('𝝓', 'ϕ', MathVariant::BoldItalic),
            ('𝟎', '0', MathVariant::Bold),
            ('𝟊', 'Ϝ', MathVariant::Bold),
            ('𝟋', 'ϝ', MathVariant::Bold),
            ('𝟙', '1', MathVariant::DoubleStruck),
            ('𝟿', '9', MathVariant::Monospace),
        ] {
            assert_eq!(MathVariant::fold(styled), Some((base, variant)), "{styled}");
            assert_eq!(variant.style(base), Some(styled), "{styled}");
        }
        for plain in ['x', 'R', 'α', '7', '+', '∑'] {
            assert_eq!(MathVariant::fold(plain), None, "{plain}");
        }
        assert_eq!(MathVariant::Normal.style('x'), None);
        // U+1D455 is the reserved hole where italic h would be.
        assert_eq!(MathVariant::fold('\u{1D455}'), None);
    }

    #[test]
    fn every_styled_form_round_trips() {
        for code in 0x1D400..0x1D800 {
            let Some(character) = char::from_u32(code) else {
                continue;
            };
            if let Some((base, variant)) = MathVariant::fold(character) {
                assert_eq!(variant.style(base), Some(character), "U+{code:X}");
            }
        }
    }
}
