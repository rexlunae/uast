//! The writing systems the checkpoints enumerate.
//!
//! Each row of the census below is a script that the vocabularies under
//! `/tank/share/models` actually contain: its Unicode name, the code-point ranges
//! its scalars were observed in, and how many distinct scalars were found. The
//! set is the models' own enumeration rather than an outside list, and
//! [`VocabularyCensus`](crate::VocabularyCensus) reproduces those counts from a
//! checkpoint at runtime.

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use super::ScriptKind;

/// A writing system: the script a text is written in.
///
/// This is a closed set, so it is a type rather than a name. `Other` holds a
/// script named by an inventory outside the census, such as a catalogue for a
/// language the checkpoints do not carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WritingSystem {
    Han,
    Hangul,
    Latin,
    Arabic,
    Greek,
    Cyrillic,
    Katakana,
    Ethiopic,
    Hiragana,
    Devanagari,
    Thai,
    Armenian,
    Bengali,
    CanadianAboriginal,
    Hebrew,
    Myanmar,
    Tibetan,
    Malayalam,
    Kannada,
    Khmer,
    Tamil,
    Georgian,
    Telugu,
    Gujarati,
    Sinhala,
    Lao,
    Nko,
    Mongolian,
    Gurmukhi,
    Syriac,
    Coptic,
    Tifinagh,
    Javanese,
    TaiTham,
    Yi,
    Bopomofo,
    Cherokee,
    Runic,
    TaiViet,
    Gothic,
    TaiLe,
    EgyptianHieroglyphs,
    Glagolitic,
    Thaana,
    Braille,
    Cuneiform,
    Mandaic,
    PhagsPa,
    Phoenician,
    Buginese,
    Balinese,
    Bamum,
    InscriptionalParthian,
    OlChiki,
    OldTurkic,
    Samaritan,
    Limbu,
    Ogham,
    Batak,
    Cham,
    Kaithi,
    Lepcha,
    Lisu,
    Modi,
    OldPersian,
    Sundanese,
    Vai,
    /// A script the census does not cover.
    Other(String),
}

impl WritingSystem {
    /// The Unicode name of the script, for messages and for a catalogue that has
    /// to write one down.
    pub fn name(&self) -> Option<&'static str> {
        match self {
            Self::Han => Some("Han"),
            Self::Hangul => Some("Hangul"),
            Self::Latin => Some("Latin"),
            Self::Arabic => Some("Arabic"),
            Self::Greek => Some("Greek"),
            Self::Cyrillic => Some("Cyrillic"),
            Self::Katakana => Some("Katakana"),
            Self::Ethiopic => Some("Ethiopic"),
            Self::Hiragana => Some("Hiragana"),
            Self::Devanagari => Some("Devanagari"),
            Self::Thai => Some("Thai"),
            Self::Armenian => Some("Armenian"),
            Self::Bengali => Some("Bengali"),
            Self::CanadianAboriginal => Some("Canadian Aboriginal"),
            Self::Hebrew => Some("Hebrew"),
            Self::Myanmar => Some("Myanmar"),
            Self::Tibetan => Some("Tibetan"),
            Self::Malayalam => Some("Malayalam"),
            Self::Kannada => Some("Kannada"),
            Self::Khmer => Some("Khmer"),
            Self::Tamil => Some("Tamil"),
            Self::Georgian => Some("Georgian"),
            Self::Telugu => Some("Telugu"),
            Self::Gujarati => Some("Gujarati"),
            Self::Sinhala => Some("Sinhala"),
            Self::Lao => Some("Lao"),
            Self::Nko => Some("Nko"),
            Self::Mongolian => Some("Mongolian"),
            Self::Gurmukhi => Some("Gurmukhi"),
            Self::Syriac => Some("Syriac"),
            Self::Coptic => Some("Coptic"),
            Self::Tifinagh => Some("Tifinagh"),
            Self::Javanese => Some("Javanese"),
            Self::TaiTham => Some("Tai Tham"),
            Self::Yi => Some("Yi"),
            Self::Bopomofo => Some("Bopomofo"),
            Self::Cherokee => Some("Cherokee"),
            Self::Runic => Some("Runic"),
            Self::TaiViet => Some("Tai Viet"),
            Self::Gothic => Some("Gothic"),
            Self::TaiLe => Some("Tai Le"),
            Self::EgyptianHieroglyphs => Some("Egyptian Hieroglyphs"),
            Self::Glagolitic => Some("Glagolitic"),
            Self::Thaana => Some("Thaana"),
            Self::Braille => Some("Braille"),
            Self::Cuneiform => Some("Cuneiform"),
            Self::Mandaic => Some("Mandaic"),
            Self::PhagsPa => Some("Phags Pa"),
            Self::Phoenician => Some("Phoenician"),
            Self::Buginese => Some("Buginese"),
            Self::Balinese => Some("Balinese"),
            Self::Bamum => Some("Bamum"),
            Self::InscriptionalParthian => Some("Inscriptional Parthian"),
            Self::OlChiki => Some("Ol Chiki"),
            Self::OldTurkic => Some("Old Turkic"),
            Self::Samaritan => Some("Samaritan"),
            Self::Limbu => Some("Limbu"),
            Self::Ogham => Some("Ogham"),
            Self::Batak => Some("Batak"),
            Self::Cham => Some("Cham"),
            Self::Kaithi => Some("Kaithi"),
            Self::Lepcha => Some("Lepcha"),
            Self::Lisu => Some("Lisu"),
            Self::Modi => Some("Modi"),
            Self::OldPersian => Some("Old Persian"),
            Self::Sundanese => Some("Sundanese"),
            Self::Vai => Some("Vai"),
            Self::Other(_) => None,
        }
    }

    /// Parses a Unicode script name, the inverse of [`WritingSystem::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Han" => Some(Self::Han),
            "Hangul" => Some(Self::Hangul),
            "Latin" => Some(Self::Latin),
            "Arabic" => Some(Self::Arabic),
            "Greek" => Some(Self::Greek),
            "Cyrillic" => Some(Self::Cyrillic),
            "Katakana" => Some(Self::Katakana),
            "Ethiopic" => Some(Self::Ethiopic),
            "Hiragana" => Some(Self::Hiragana),
            "Devanagari" => Some(Self::Devanagari),
            "Thai" => Some(Self::Thai),
            "Armenian" => Some(Self::Armenian),
            "Bengali" => Some(Self::Bengali),
            "Canadian Aboriginal" => Some(Self::CanadianAboriginal),
            "Hebrew" => Some(Self::Hebrew),
            "Myanmar" => Some(Self::Myanmar),
            "Tibetan" => Some(Self::Tibetan),
            "Malayalam" => Some(Self::Malayalam),
            "Kannada" => Some(Self::Kannada),
            "Khmer" => Some(Self::Khmer),
            "Tamil" => Some(Self::Tamil),
            "Georgian" => Some(Self::Georgian),
            "Telugu" => Some(Self::Telugu),
            "Gujarati" => Some(Self::Gujarati),
            "Sinhala" => Some(Self::Sinhala),
            "Lao" => Some(Self::Lao),
            "Nko" => Some(Self::Nko),
            "Mongolian" => Some(Self::Mongolian),
            "Gurmukhi" => Some(Self::Gurmukhi),
            "Syriac" => Some(Self::Syriac),
            "Coptic" => Some(Self::Coptic),
            "Tifinagh" => Some(Self::Tifinagh),
            "Javanese" => Some(Self::Javanese),
            "Tai Tham" => Some(Self::TaiTham),
            "Yi" => Some(Self::Yi),
            "Bopomofo" => Some(Self::Bopomofo),
            "Cherokee" => Some(Self::Cherokee),
            "Runic" => Some(Self::Runic),
            "Tai Viet" => Some(Self::TaiViet),
            "Gothic" => Some(Self::Gothic),
            "Tai Le" => Some(Self::TaiLe),
            "Egyptian Hieroglyphs" => Some(Self::EgyptianHieroglyphs),
            "Glagolitic" => Some(Self::Glagolitic),
            "Thaana" => Some(Self::Thaana),
            "Braille" => Some(Self::Braille),
            "Cuneiform" => Some(Self::Cuneiform),
            "Mandaic" => Some(Self::Mandaic),
            "Phags Pa" => Some(Self::PhagsPa),
            "Phoenician" => Some(Self::Phoenician),
            "Buginese" => Some(Self::Buginese),
            "Balinese" => Some(Self::Balinese),
            "Bamum" => Some(Self::Bamum),
            "Inscriptional Parthian" => Some(Self::InscriptionalParthian),
            "Ol Chiki" => Some(Self::OlChiki),
            "Old Turkic" => Some(Self::OldTurkic),
            "Samaritan" => Some(Self::Samaritan),
            "Limbu" => Some(Self::Limbu),
            "Ogham" => Some(Self::Ogham),
            "Batak" => Some(Self::Batak),
            "Cham" => Some(Self::Cham),
            "Kaithi" => Some(Self::Kaithi),
            "Lepcha" => Some(Self::Lepcha),
            "Lisu" => Some(Self::Lisu),
            "Modi" => Some(Self::Modi),
            "Old Persian" => Some(Self::OldPersian),
            "Sundanese" => Some(Self::Sundanese),
            "Vai" => Some(Self::Vai),
            _ => None,
        }
    }

    /// The typology of the script: an alphabet, an abjad, an abugida, a
    /// syllabary, a logosyllabary, or a featural system.
    ///
    /// The typology is carried by the census row, so it covers exactly the
    /// scripts the vocabularies enumerate; a script named by `Other` has no row
    /// and so no typology here.
    pub fn kind(&self) -> Option<ScriptKind> {
        CENSUS
            .iter()
            .find(|(system, _, _, _)| system == self)
            .map(|(_, _, _, kind)| *kind)
    }

    /// Classifies a character into the script whose observed ranges cover it.
    ///
    /// The ranges are the ones the census found, not a copy of Unicode's block
    /// table, so a scalar the checkpoints do not carry has no writing system here
    /// even where Unicode assigns it to a script.
    pub fn of(character: char) -> Option<Self> {
        // The narrowest matching range wins: a script that shares a block with a
        // neighbour, such as the Coptic letters inside the Greek block, claims
        // only its own scalars, and a narrower range is the more specific claim.
        let mut narrowest: Option<(u32, &WritingSystem)> = None;
        for (system, ranges, _, _) in CENSUS {
            for (start, end) in *ranges {
                if !(*start..=*end).contains(&character) {
                    continue;
                }
                let width = u32::from(*end) - u32::from(*start);
                if narrowest.is_none_or(|(known, _)| width < known) {
                    narrowest = Some((width, system));
                }
            }
        }
        narrowest.map(|(_, system)| system.clone())
    }

    /// Classifies a grapheme cluster: from its base scalar, falling back to the
    /// first scalar of its canonical (NFC) form when canonical equivalence
    /// changes the leading scalar, as with the Kelvin sign canonicalizing to
    /// `K`.
    pub fn of_grapheme(cluster: &str) -> Option<Self> {
        Self::of(cluster.chars().next()?).or_else(|| cluster.nfc().next().and_then(Self::of))
    }
}

/// The ranges one script's scalars were observed in.
type ObservedRanges = &'static [(char, char)];

/// One row of the census: a script, the ranges its scalars were observed in,
/// how many distinct scalars were observed, and the typology of the script.
type CensusRow = (WritingSystem, ObservedRanges, u32, ScriptKind);

/// One row per script the vocabularies carry.
const CENSUS: &[CensusRow] = &[
    (
        WritingSystem::Han,
        &[
            ('\u{2E80}', '\u{2FDF}'),
            ('\u{3005}', '\u{3007}'),
            ('\u{3038}', '\u{303B}'),
            ('\u{3400}', '\u{4DBF}'),
            ('\u{4E00}', '\u{9FFF}'),
            ('\u{F900}', '\u{FAFF}'),
            ('\u{20000}', '\u{2A6DF}'),
            ('\u{2A700}', '\u{2CEAF}'),
        ],
        9404,
        ScriptKind::Logosyllabary,
    ),
    (
        WritingSystem::Hangul,
        &[
            ('\u{1100}', '\u{11FF}'),
            ('\u{3130}', '\u{318F}'),
            ('\u{AC00}', '\u{D7FF}'),
        ],
        2606,
        ScriptKind::Featural,
    ),
    (
        WritingSystem::Latin,
        &[
            ('\u{0041}', '\u{005A}'),
            ('\u{0061}', '\u{007A}'),
            ('\u{00C0}', '\u{00D6}'),
            ('\u{00D8}', '\u{00F6}'),
            ('\u{00F8}', '\u{02AF}'),
            ('\u{1D00}', '\u{1DBF}'),
            ('\u{1E00}', '\u{1EFF}'),
            ('\u{2C60}', '\u{2C7F}'),
            ('\u{A720}', '\u{A7FF}'),
            ('\u{FB00}', '\u{FB06}'),
        ],
        709,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Arabic,
        &[
            ('\u{0600}', '\u{06FF}'),
            ('\u{0750}', '\u{077F}'),
            ('\u{FB50}', '\u{FDFF}'),
            ('\u{FE70}', '\u{FEFF}'),
        ],
        542,
        ScriptKind::Abjad,
    ),
    (
        WritingSystem::Greek,
        &[('\u{0370}', '\u{03FF}'), ('\u{1F00}', '\u{1FFF}')],
        227,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Cyrillic,
        &[
            ('\u{0400}', '\u{052F}'),
            ('\u{1C80}', '\u{1C8F}'),
            ('\u{A640}', '\u{A69F}'),
        ],
        219,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Katakana,
        &[
            ('\u{30A0}', '\u{30FF}'),
            ('\u{31F0}', '\u{31FF}'),
            ('\u{FF66}', '\u{FF9F}'),
        ],
        155,
        ScriptKind::Syllabary,
    ),
    (
        WritingSystem::Ethiopic,
        &[('\u{1200}', '\u{139F}')],
        118,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Hiragana,
        &[('\u{3040}', '\u{309F}')],
        90,
        ScriptKind::Syllabary,
    ),
    (
        WritingSystem::Devanagari,
        &[('\u{0900}', '\u{097F}')],
        82,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Thai,
        &[('\u{0E00}', '\u{0E7F}')],
        82,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Armenian,
        &[('\u{0530}', '\u{058F}')],
        79,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Bengali,
        &[('\u{0980}', '\u{09FF}')],
        75,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::CanadianAboriginal,
        &[('\u{1400}', '\u{167F}')],
        72,
        ScriptKind::Syllabary,
    ),
    (
        WritingSystem::Hebrew,
        &[('\u{0590}', '\u{05FF}'), ('\u{FB1D}', '\u{FB4F}')],
        70,
        ScriptKind::Abjad,
    ),
    (
        WritingSystem::Myanmar,
        &[('\u{1000}', '\u{109F}')],
        49,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Tibetan,
        &[('\u{0F00}', '\u{0FFF}')],
        49,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Malayalam,
        &[('\u{0D00}', '\u{0D7F}')],
        43,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Kannada,
        &[('\u{0C80}', '\u{0CFF}')],
        41,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Khmer,
        &[('\u{1780}', '\u{17FF}')],
        41,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Tamil,
        &[('\u{0B80}', '\u{0BFF}')],
        40,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Georgian,
        &[('\u{10A0}', '\u{10FF}'), ('\u{1C90}', '\u{1CBF}')],
        37,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Telugu,
        &[('\u{0C00}', '\u{0C7F}')],
        36,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Gujarati,
        &[('\u{0A80}', '\u{0AFF}')],
        34,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Sinhala,
        &[('\u{0D80}', '\u{0DFF}')],
        34,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Lao,
        &[('\u{0E80}', '\u{0EFF}')],
        33,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Nko,
        &[('\u{07C0}', '\u{07FF}')],
        32,
        ScriptKind::Abjad,
    ),
    (
        WritingSystem::Mongolian,
        &[('\u{1800}', '\u{18AF}')],
        31,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Gurmukhi,
        &[('\u{0A00}', '\u{0A7F}')],
        30,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Syriac,
        &[('\u{0700}', '\u{074F}'), ('\u{0860}', '\u{086F}')],
        30,
        ScriptKind::Abjad,
    ),
    (
        WritingSystem::Coptic,
        &[('\u{03E2}', '\u{03EF}'), ('\u{2C80}', '\u{2CFF}')],
        27,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Tifinagh,
        &[('\u{2D30}', '\u{2D7F}')],
        25,
        ScriptKind::Abjad,
    ),
    (
        WritingSystem::Javanese,
        &[('\u{A980}', '\u{A9DF}')],
        22,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::TaiTham,
        &[('\u{1A20}', '\u{1AAF}')],
        20,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Yi,
        &[('\u{A000}', '\u{A4CF}')],
        17,
        ScriptKind::Syllabary,
    ),
    (
        WritingSystem::Bopomofo,
        &[('\u{3100}', '\u{312F}')],
        16,
        ScriptKind::Syllabary,
    ),
    (
        WritingSystem::Cherokee,
        &[('\u{13A0}', '\u{13FF}')],
        15,
        ScriptKind::Syllabary,
    ),
    (
        WritingSystem::Runic,
        &[('\u{16A0}', '\u{16FF}')],
        13,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::TaiViet,
        &[('\u{AA80}', '\u{AADF}')],
        13,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Gothic,
        &[('\u{10330}', '\u{1034F}')],
        10,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::TaiLe,
        &[('\u{1950}', '\u{197F}')],
        10,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::EgyptianHieroglyphs,
        &[('\u{13000}', '\u{1342F}')],
        9,
        ScriptKind::Logosyllabary,
    ),
    (
        WritingSystem::Glagolitic,
        &[('\u{2C00}', '\u{2C5F}')],
        9,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Thaana,
        &[('\u{0780}', '\u{07BF}')],
        8,
        ScriptKind::Abjad,
    ),
    (
        WritingSystem::Braille,
        &[('\u{2800}', '\u{28FF}')],
        6,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Cuneiform,
        &[('\u{12000}', '\u{123FF}')],
        6,
        ScriptKind::Logosyllabary,
    ),
    (
        WritingSystem::Mandaic,
        &[('\u{0840}', '\u{085F}')],
        6,
        ScriptKind::Abjad,
    ),
    (
        WritingSystem::PhagsPa,
        &[('\u{A840}', '\u{A87F}')],
        6,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Phoenician,
        &[('\u{10900}', '\u{1091F}')],
        6,
        ScriptKind::Abjad,
    ),
    (
        WritingSystem::Buginese,
        &[('\u{1A00}', '\u{1A1F}')],
        5,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Balinese,
        &[('\u{1B00}', '\u{1B7F}')],
        4,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Bamum,
        &[('\u{16800}', '\u{16A3F}')],
        4,
        ScriptKind::Syllabary,
    ),
    (
        WritingSystem::InscriptionalParthian,
        &[('\u{10B40}', '\u{10B5F}')],
        4,
        ScriptKind::Abjad,
    ),
    (
        WritingSystem::OlChiki,
        &[('\u{1C50}', '\u{1C7F}')],
        4,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::OldTurkic,
        &[('\u{10C00}', '\u{10C4F}')],
        4,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Samaritan,
        &[('\u{0800}', '\u{083F}')],
        4,
        ScriptKind::Abjad,
    ),
    (
        WritingSystem::Limbu,
        &[('\u{1900}', '\u{194F}')],
        3,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Ogham,
        &[('\u{1680}', '\u{169F}')],
        3,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Batak,
        &[('\u{1BC0}', '\u{1BFF}')],
        1,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Cham,
        &[('\u{AA00}', '\u{AA5F}')],
        1,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Kaithi,
        &[('\u{11080}', '\u{110CF}')],
        1,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Lepcha,
        &[('\u{1C00}', '\u{1C4F}')],
        1,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Lisu,
        &[('\u{A4D0}', '\u{A4FF}')],
        1,
        ScriptKind::Alphabet,
    ),
    (
        WritingSystem::Modi,
        &[('\u{11600}', '\u{1165F}')],
        1,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::OldPersian,
        &[('\u{103A0}', '\u{103DF}')],
        1,
        ScriptKind::Syllabary,
    ),
    (
        WritingSystem::Sundanese,
        &[('\u{1B80}', '\u{1BBF}')],
        1,
        ScriptKind::Abugida,
    ),
    (
        WritingSystem::Vai,
        &[('\u{A500}', '\u{A63F}')],
        1,
        ScriptKind::Syllabary,
    ),
];

#[cfg(test)]
mod tests {
    use super::{CENSUS, ScriptKind, WritingSystem};

    #[test]
    fn every_row_of_the_census_is_reachable_from_its_own_ranges() {
        for (system, ranges, count, _) in CENSUS {
            assert!(*count > 0, "{system:?}");
            let (start, end) = ranges[0];
            assert_eq!(WritingSystem::of(start), Some(system.clone()), "{system:?}");
            assert_eq!(WritingSystem::of(end), Some(system.clone()), "{system:?}");
        }
    }

    #[test]
    fn every_census_script_is_named_and_named_back() {
        for (system, _, _, _) in CENSUS {
            let name = system.name().expect("a census script has a name");
            assert_eq!(
                WritingSystem::from_name(name),
                Some(system.clone()),
                "{name}"
            );
        }
        assert_eq!(WritingSystem::from_name("Klingon"), None);
    }

    #[test]
    fn scripts_the_checkpoints_carry_are_recognized() {
        assert_eq!(WritingSystem::of('猫'), Some(WritingSystem::Han));
        assert_eq!(WritingSystem::of('あ'), Some(WritingSystem::Hiragana));
        assert_eq!(WritingSystem::of('ア'), Some(WritingSystem::Katakana));
        assert_eq!(WritingSystem::of('한'), Some(WritingSystem::Hangul));
        assert_eq!(WritingSystem::of('Ж'), Some(WritingSystem::Cyrillic));
        assert_eq!(WritingSystem::of('α'), Some(WritingSystem::Greek));
        assert_eq!(WritingSystem::of('ب'), Some(WritingSystem::Arabic));
        assert_eq!(WritingSystem::of('א'), Some(WritingSystem::Hebrew));
        assert_eq!(WritingSystem::of('क'), Some(WritingSystem::Devanagari));
        assert_eq!(WritingSystem::of('ก'), Some(WritingSystem::Thai));
        assert_eq!(WritingSystem::of('ქ'), Some(WritingSystem::Georgian));
        assert_eq!(WritingSystem::of('Ա'), Some(WritingSystem::Armenian));
        assert_eq!(WritingSystem::of('ሀ'), Some(WritingSystem::Ethiopic));
    }

    #[test]
    fn every_census_script_carries_its_typology() {
        for (system, _, _, kind) in CENSUS {
            assert_eq!(system.kind(), Some(*kind), "{system:?}");
        }
        // The typology the census gives the scripts a reader will check first.
        assert_eq!(WritingSystem::Han.kind(), Some(ScriptKind::Logosyllabary));
        assert_eq!(WritingSystem::Hangul.kind(), Some(ScriptKind::Featural));
        assert_eq!(WritingSystem::Latin.kind(), Some(ScriptKind::Alphabet));
        assert_eq!(WritingSystem::Arabic.kind(), Some(ScriptKind::Abjad));
        assert_eq!(WritingSystem::Devanagari.kind(), Some(ScriptKind::Abugida));
        assert_eq!(WritingSystem::Hiragana.kind(), Some(ScriptKind::Syllabary));
        assert_eq!(WritingSystem::Other("Klingon".into()).kind(), None);
    }

    #[test]
    fn scalars_outside_the_census_have_no_writing_system() {
        assert_eq!(WritingSystem::of(','), None);
        assert_eq!(WritingSystem::of(' '), None);
    }

    #[test]
    fn a_grapheme_uses_its_base_scalar() {
        assert_eq!(WritingSystem::of_grapheme("猫"), Some(WritingSystem::Han));
        // n followed by COMBINING TILDE is one cluster whose base is Latin.
        assert_eq!(
            WritingSystem::of_grapheme("n\u{303}"),
            Some(WritingSystem::Latin)
        );
        assert_eq!(WritingSystem::of_grapheme("\u{301}"), None);
    }
}
