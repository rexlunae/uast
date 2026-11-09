//! The writing systems the checkpoints enumerate.
//!
//! Each row of the census below is a script that the vocabularies under
//! `/tank/share/models` actually contain: its Unicode name, the code-point ranges
//! its scalars were observed in, and how many distinct scalars were found. The
//! set is the models' own enumeration rather than an outside list, and
//! [`VocabularyCensus`](crate::VocabularyCensus) reproduces those counts from a
//! checkpoint at runtime.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

use super::{ScriptCode, ScriptKind};
use icu_properties::props::Script as UnicodeScript;
use icu_properties::{CodePointMapData, PropertyNamesShort, PropertyParser};

/// A writing system: the script a text is written in.
///
/// This is a closed set, so it is a type rather than a name. The named variants
/// are the scripts the census found; every other script is `Other`, named by its
/// ISO 15924 code, so Adlam is `Other(Adlm)` and Klingon `Other(Piqd)`. Every
/// writing system has a [`code`](Self::code).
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
    /// A script the census does not cover, by its ISO 15924 code.
    #[serde(deserialize_with = "code_or_legacy_name")]
    Other(ScriptCode),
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

    /// The ISO 15924 code of the script: `Latn`, `Hani`, `Adlm`.
    pub fn code(&self) -> ScriptCode {
        match self {
            Self::Other(code) => *code,
            named => {
                let name = named.name().expect("a named variant has a name");
                let script = PropertyParser::<UnicodeScript>::new()
                    .get_strict(&name.replace(' ', "_"))
                    .expect("every census script is a Unicode script");
                code_of(script).expect("every Unicode script has a code")
            }
        }
    }

    /// The writing system an ISO 15924 code names: the census variant when the
    /// census carries the script, and `Other` otherwise.
    pub fn from_code(code: ScriptCode) -> Self {
        // Devin review: resolving every census row's code on each call made
        // classifying a long passage in an uncatalogued script repeat the
        // whole scan per character, so the codes are resolved once.
        static CENSUS_CODES: OnceLock<Vec<(ScriptCode, WritingSystem)>> = OnceLock::new();
        CENSUS_CODES
            .get_or_init(|| {
                CENSUS
                    .iter()
                    .map(|(system, _, _, _)| (system.code(), system.clone()))
                    .collect()
            })
            .iter()
            .find(|(known, _)| *known == code)
            .map(|(_, system)| system.clone())
            .unwrap_or(Self::Other(code))
    }

    /// Classifies a character into the script it is written in.
    ///
    /// The census ranges are consulted first, because they were tuned to keep
    /// letters that share a block with a neighbour in their own script. A scalar
    /// outside them takes its Unicode Script property, so every encoded script is
    /// recognized. Scalars Unicode assigns to no one script — `Common`
    /// (punctuation, digits, emoji, the Hawaiian ʻokina) and `Inherited`
    /// (combining marks) — have no writing system of their own.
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
        if let Some((_, system)) = narrowest {
            return Some(system.clone());
        }
        let script = CodePointMapData::<UnicodeScript>::new().get(character);
        if matches!(
            script,
            UnicodeScript::Common | UnicodeScript::Inherited | UnicodeScript::Unknown
        ) {
            return None;
        }
        code_of(script).map(Self::from_code)
    }

    /// Classifies a grapheme cluster: from its base scalar, falling back to the
    /// first scalar of its canonical (NFC) form when canonical equivalence
    /// changes the leading scalar, as with the Kelvin sign canonicalizing to
    /// `K`.
    pub fn of_grapheme(cluster: &str) -> Option<Self> {
        Self::of(cluster.chars().next()?).or_else(|| cluster.nfc().next().and_then(Self::of))
    }
}

/// Reads `Other`'s payload: an ISO 15924 code, or, for catalogs written while
/// `Other` held a free-form name, the Unicode name of a script (`Adlam`,
/// `Hanifi Rohingya`), which is mapped to its code. A name Unicode does not
/// know is an error, because no code can be inferred from it.
fn code_or_legacy_name<'de, D>(deserializer: D) -> Result<ScriptCode, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let text = String::deserialize(deserializer)?;
    if let Ok(code) = text.parse::<ScriptCode>() {
        return Ok(code);
    }
    PropertyParser::<UnicodeScript>::new()
        .get_loose(&text)
        .and_then(code_of)
        .ok_or_else(|| {
            serde::de::Error::custom(format!(
                "{text:?} is neither an ISO 15924 script code nor a Unicode script name"
            ))
        })
}

/// The ISO 15924 code Unicode gives a script.
fn code_of(script: UnicodeScript) -> Option<ScriptCode> {
    PropertyNamesShort::<UnicodeScript>::new()
        .get_locale_script(script)
        .and_then(|code| code.as_str().parse().ok())
}

/// The ranges one script's scalars were observed in.
type ObservedRanges = &'static [(char, char)];

/// One row of the census: a script, the ranges its scalars were observed in,
/// how many distinct scalars were observed, and the typology of the script.
type CensusRow = (WritingSystem, ObservedRanges, u32, ScriptKind);

/// One row per script the vocabularies carry.
#[rustfmt::skip]
const CENSUS: &[CensusRow] = &[
    (WritingSystem::Han, &[('\u{2E80}', '\u{2FDF}'), ('\u{3005}', '\u{3007}'), ('\u{3021}', '\u{3029}'), ('\u{3038}', '\u{303B}'), ('\u{3400}', '\u{4DBF}'), ('\u{4E00}', '\u{9FFF}'), ('\u{F900}', '\u{FAFF}'), ('\u{20000}', '\u{2A6DF}'), ('\u{2A700}', '\u{2EE5F}'), ('\u{30000}', '\u{323AF}')], 9404, ScriptKind::Logosyllabary),
    (WritingSystem::Hangul, &[('\u{1100}', '\u{11FF}'), ('\u{3130}', '\u{318F}'), ('\u{A960}', '\u{A97F}'), ('\u{AC00}', '\u{D7FF}')], 2606, ScriptKind::Featural),
    (WritingSystem::Latin, &[('\u{0041}', '\u{005A}'), ('\u{0061}', '\u{007A}'), ('\u{00C0}', '\u{00D6}'), ('\u{00D8}', '\u{00F6}'), ('\u{00F8}', '\u{02AF}'), ('\u{1D00}', '\u{1D25}'), ('\u{1D2C}', '\u{1DBF}'), ('\u{1E00}', '\u{1EFF}'), ('\u{2C60}', '\u{2C7F}'), ('\u{A720}', '\u{A7FF}'), ('\u{A78D}', '\u{A78D}'), ('\u{AB30}', '\u{AB6F}'), ('\u{FB00}', '\u{FB06}')], 707, ScriptKind::Alphabet),
    (WritingSystem::Arabic, &[('\u{0600}', '\u{06FF}'), ('\u{0750}', '\u{077F}'), ('\u{0870}', '\u{08FF}'), ('\u{FB50}', '\u{FDFF}'), ('\u{FE70}', '\u{FEFF}'), ('\u{1EE00}', '\u{1EEFF}')], 542, ScriptKind::Abjad),
    (WritingSystem::Greek, &[('\u{0370}', '\u{03E1}'), ('\u{03F0}', '\u{03FF}'), ('\u{1D26}', '\u{1D2A}'), ('\u{1F00}', '\u{1FFF}'), ('\u{10140}', '\u{1018F}')], 222, ScriptKind::Alphabet),
    (WritingSystem::Cyrillic, &[('\u{0400}', '\u{052F}'), ('\u{1C80}', '\u{1C8F}'), ('\u{1D2B}', '\u{1D2B}'), ('\u{2DE0}', '\u{2DFF}'), ('\u{A640}', '\u{A69F}'), ('\u{1E030}', '\u{1E08F}')], 219, ScriptKind::Alphabet),
    (WritingSystem::Katakana, &[('\u{30A0}', '\u{30FF}'), ('\u{31F0}', '\u{31FF}'), ('\u{FF66}', '\u{FF9F}'), ('\u{1AFF0}', '\u{1B0FF}')], 155, ScriptKind::Syllabary),
    (WritingSystem::Ethiopic, &[('\u{1200}', '\u{139F}'), ('\u{2D80}', '\u{2DDF}'), ('\u{AB00}', '\u{AB2F}'), ('\u{1E7E0}', '\u{1E7FF}')], 118, ScriptKind::Abugida),
    (WritingSystem::Hiragana, &[('\u{3040}', '\u{309F}'), ('\u{1B001}', '\u{1B11F}')], 90, ScriptKind::Syllabary),
    (WritingSystem::Devanagari, &[('\u{0900}', '\u{097F}'), ('\u{A8E0}', '\u{A8FF}'), ('\u{11B00}', '\u{11B5F}')], 82, ScriptKind::Abugida),
    (WritingSystem::Thai, &[('\u{0E00}', '\u{0E7F}')], 82, ScriptKind::Abugida),
    (WritingSystem::Armenian, &[('\u{0530}', '\u{058F}'), ('\u{FB13}', '\u{FB17}')], 79, ScriptKind::Alphabet),
    (WritingSystem::Bengali, &[('\u{0980}', '\u{09FF}')], 75, ScriptKind::Abugida),
    (WritingSystem::CanadianAboriginal, &[('\u{1400}', '\u{167F}'), ('\u{18B0}', '\u{18FF}'), ('\u{11AB0}', '\u{11ABF}')], 72, ScriptKind::Syllabary),
    (WritingSystem::Hebrew, &[('\u{0590}', '\u{05FF}'), ('\u{FB1D}', '\u{FB4F}')], 70, ScriptKind::Abjad),
    (WritingSystem::Myanmar, &[('\u{1000}', '\u{109F}'), ('\u{A9E0}', '\u{A9FF}'), ('\u{AA60}', '\u{AA7F}')], 49, ScriptKind::Abugida),
    (WritingSystem::Tibetan, &[('\u{0F00}', '\u{0FFF}')], 49, ScriptKind::Abugida),
    (WritingSystem::Malayalam, &[('\u{0D00}', '\u{0D7F}')], 43, ScriptKind::Abugida),
    (WritingSystem::Kannada, &[('\u{0C80}', '\u{0CFF}')], 41, ScriptKind::Abugida),
    (WritingSystem::Khmer, &[('\u{1780}', '\u{17FF}'), ('\u{19E0}', '\u{19FF}')], 41, ScriptKind::Abugida),
    (WritingSystem::Tamil, &[('\u{0B80}', '\u{0BFF}'), ('\u{11FC0}', '\u{11FFF}')], 40, ScriptKind::Abugida),
    (WritingSystem::Georgian, &[('\u{10A0}', '\u{10FF}'), ('\u{1C90}', '\u{1CBF}'), ('\u{2D00}', '\u{2D2F}')], 37, ScriptKind::Alphabet),
    (WritingSystem::Telugu, &[('\u{0C00}', '\u{0C7F}')], 36, ScriptKind::Abugida),
    (WritingSystem::Gujarati, &[('\u{0A80}', '\u{0AFF}')], 34, ScriptKind::Abugida),
    (WritingSystem::Sinhala, &[('\u{0D80}', '\u{0DFF}'), ('\u{111E0}', '\u{111FF}')], 34, ScriptKind::Abugida),
    (WritingSystem::Lao, &[('\u{0E80}', '\u{0EFF}')], 33, ScriptKind::Abugida),
    (WritingSystem::Nko, &[('\u{07C0}', '\u{07FF}')], 32, ScriptKind::Alphabet),
    (WritingSystem::Mongolian, &[('\u{1800}', '\u{18AF}'), ('\u{11660}', '\u{1167F}')], 31, ScriptKind::Alphabet),
    (WritingSystem::Gurmukhi, &[('\u{0A00}', '\u{0A7F}')], 30, ScriptKind::Abugida),
    (WritingSystem::Syriac, &[('\u{0700}', '\u{074F}'), ('\u{0860}', '\u{086F}')], 30, ScriptKind::Abjad),
    (WritingSystem::Coptic, &[('\u{03E2}', '\u{03EF}'), ('\u{2C80}', '\u{2CFF}')], 27, ScriptKind::Alphabet),
    (WritingSystem::Tifinagh, &[('\u{2D30}', '\u{2D7F}')], 25, ScriptKind::Abjad),
    (WritingSystem::Javanese, &[('\u{A980}', '\u{A9DF}')], 22, ScriptKind::Abugida),
    (WritingSystem::TaiTham, &[('\u{1A20}', '\u{1AAF}')], 20, ScriptKind::Abugida),
    (WritingSystem::Yi, &[('\u{A000}', '\u{A4CF}')], 17, ScriptKind::Syllabary),
    (WritingSystem::Bopomofo, &[('\u{3100}', '\u{312F}'), ('\u{31A0}', '\u{31BF}')], 16, ScriptKind::SemiSyllabary),
    (WritingSystem::Cherokee, &[('\u{13A0}', '\u{13FF}'), ('\u{AB70}', '\u{ABBF}')], 15, ScriptKind::Syllabary),
    (WritingSystem::Runic, &[('\u{16A0}', '\u{16FF}')], 13, ScriptKind::Alphabet),
    (WritingSystem::TaiViet, &[('\u{AA80}', '\u{AADF}')], 13, ScriptKind::Abugida),
    (WritingSystem::Gothic, &[('\u{10330}', '\u{1034F}')], 10, ScriptKind::Alphabet),
    (WritingSystem::TaiLe, &[('\u{1950}', '\u{197F}')], 10, ScriptKind::Alphabet),
    (WritingSystem::EgyptianHieroglyphs, &[('\u{13000}', '\u{143FF}')], 9, ScriptKind::Logosyllabary),
    (WritingSystem::Glagolitic, &[('\u{2C00}', '\u{2C5F}'), ('\u{1E000}', '\u{1E02F}')], 9, ScriptKind::Alphabet),
    (WritingSystem::Thaana, &[('\u{0780}', '\u{07BF}')], 8, ScriptKind::Abjad),
    (WritingSystem::Braille, &[('\u{2800}', '\u{28FF}')], 6, ScriptKind::Alphabet),
    (WritingSystem::Cuneiform, &[('\u{12000}', '\u{1247F}')], 6, ScriptKind::Logosyllabary),
    (WritingSystem::Mandaic, &[('\u{0840}', '\u{085F}')], 6, ScriptKind::Abjad),
    (WritingSystem::PhagsPa, &[('\u{A840}', '\u{A87F}')], 6, ScriptKind::Abugida),
    (WritingSystem::Phoenician, &[('\u{10900}', '\u{1091F}')], 6, ScriptKind::Abjad),
    (WritingSystem::Buginese, &[('\u{1A00}', '\u{1A1F}')], 5, ScriptKind::Abugida),
    (WritingSystem::Balinese, &[('\u{1B00}', '\u{1B7F}')], 4, ScriptKind::Abugida),
    (WritingSystem::Bamum, &[('\u{A6A0}', '\u{A6FF}'), ('\u{16800}', '\u{16A3F}')], 4, ScriptKind::Syllabary),
    (WritingSystem::InscriptionalParthian, &[('\u{10B40}', '\u{10B5F}')], 4, ScriptKind::Abjad),
    (WritingSystem::OlChiki, &[('\u{1C50}', '\u{1C7F}')], 4, ScriptKind::Alphabet),
    (WritingSystem::OldTurkic, &[('\u{10C00}', '\u{10C4F}')], 4, ScriptKind::Alphabet),
    (WritingSystem::Samaritan, &[('\u{0800}', '\u{083F}')], 4, ScriptKind::Abjad),
    (WritingSystem::Limbu, &[('\u{1900}', '\u{194F}')], 3, ScriptKind::Abugida),
    (WritingSystem::Ogham, &[('\u{1680}', '\u{169F}')], 3, ScriptKind::Alphabet),
    (WritingSystem::Batak, &[('\u{1BC0}', '\u{1BFF}')], 1, ScriptKind::Abugida),
    (WritingSystem::Cham, &[('\u{AA00}', '\u{AA5F}')], 1, ScriptKind::Abugida),
    (WritingSystem::Kaithi, &[('\u{11080}', '\u{110CF}')], 1, ScriptKind::Abugida),
    (WritingSystem::Lepcha, &[('\u{1C00}', '\u{1C4F}')], 1, ScriptKind::Abugida),
    (WritingSystem::Lisu, &[('\u{A4D0}', '\u{A4FF}'), ('\u{11FB0}', '\u{11FBF}')], 1, ScriptKind::Alphabet),
    (WritingSystem::Modi, &[('\u{11600}', '\u{1165F}')], 1, ScriptKind::Abugida),
    (WritingSystem::OldPersian, &[('\u{103A0}', '\u{103DF}')], 1, ScriptKind::Syllabary),
    (WritingSystem::Sundanese, &[('\u{1B80}', '\u{1BBF}'), ('\u{1CC0}', '\u{1CCF}')], 1, ScriptKind::Abugida),
    (WritingSystem::Vai, &[('\u{A500}', '\u{A63F}')], 1, ScriptKind::Syllabary),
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
        assert_eq!(WritingSystem::Other("Piqd".parse().unwrap()).kind(), None);
    }

    #[test]
    fn scalars_outside_the_census_have_no_writing_system() {
        assert_eq!(WritingSystem::of(','), None);
        assert_eq!(WritingSystem::of(' '), None);
    }

    #[test]
    fn every_census_script_has_its_iso_code_and_back() {
        for (system, _, _, _) in CENSUS {
            let code = system.code();
            assert_eq!(WritingSystem::from_code(code), system.clone(), "{code}");
        }
        assert_eq!(WritingSystem::Latin.code().as_str(), "Latn");
        assert_eq!(WritingSystem::Han.code().as_str(), "Hani");
        assert_eq!(WritingSystem::PhagsPa.code().as_str(), "Phag");
        assert_eq!(WritingSystem::CanadianAboriginal.code().as_str(), "Cans");
    }

    #[test]
    fn scripts_outside_the_census_are_named_by_their_code() {
        // Adlam (Fulani), Osage, Hanifi Rohingya, Sutton SignWriting, Vithkuqi.
        for (character, code) in [
            ('\u{1E900}', "Adlm"),
            ('\u{104B0}', "Osge"),
            ('\u{10D00}', "Rohg"),
            ('\u{1D800}', "Sgnw"),
            ('\u{10570}', "Vith"),
        ] {
            assert_eq!(
                WritingSystem::of(character),
                Some(WritingSystem::Other(code.parse().unwrap())),
                "{code}"
            );
        }
        // A Latin letter outside the observed ranges is still Latin.
        assert_eq!(WritingSystem::of('\u{A7C0}'), Some(WritingSystem::Latin));
        // Common and Inherited scalars belong to no one script.
        for character in ['\u{02BB}', '7', '😀', '\u{0301}'] {
            assert_eq!(WritingSystem::of(character), None, "{character:?}");
        }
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

    #[test]
    fn letters_shared_with_a_neighbouring_block_keep_their_script() {
        // The phonetic extensions carry two Greek letters and one Cyrillic one.
        assert_eq!(WritingSystem::of('\u{1D26}'), Some(WritingSystem::Greek));
        assert_eq!(WritingSystem::of('\u{1D2B}'), Some(WritingSystem::Cyrillic));
        // Cyrillic Extended-A is combining letters, and still Cyrillic.
        assert_eq!(WritingSystem::of('\u{2DE0}'), Some(WritingSystem::Cyrillic));
        // Coptic keeps the letters it has inside the Greek block.
        assert_eq!(WritingSystem::of('\u{3E2}'), Some(WritingSystem::Coptic));
    }

    #[test]
    fn the_typology_matches_the_script_it_describes() {
        assert_eq!(
            WritingSystem::Bopomofo.kind(),
            Some(ScriptKind::SemiSyllabary)
        );
        assert_eq!(WritingSystem::Nko.kind(), Some(ScriptKind::Alphabet));
        assert_eq!(WritingSystem::Hebrew.kind(), Some(ScriptKind::Abjad));
        assert_eq!(WritingSystem::Cherokee.kind(), Some(ScriptKind::Syllabary));
    }

    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn the_census_is_exactly_what_the_checkpoints_enumerate() {
        let read = |path: &str| {
            crate::VocabularyCensus::from_tokenizer_json(&std::fs::read_to_string(path).ok()?).ok()
        };
        let paths = [
            "/tank/share/models/qwen3-dense/tokenizer.json",
            "/tank/share/models/tokenizer.json",
        ];
        let Some(census) = paths
            .iter()
            .filter_map(|path| read(path))
            .reduce(|left, right| left.union(&right))
        else {
            return;
        };

        // Every row holds the count the checkpoints report, and they carry no
        // script this table does not name.
        for (system, _, count, _) in CENSUS {
            assert_eq!(census.count(system), *count as usize, "{system:?}");
        }
        assert_eq!(census.scripts().len(), CENSUS.len());
    }

    #[test]
    fn other_reads_codes_and_legacy_unicode_names() {
        // Devin review: catalogs written while `Other` held a free-form name
        // must still load where the name identifies a script.
        let code: WritingSystem = serde_json::from_str(r#"{"Other":"Adlm"}"#).unwrap();
        assert_eq!(code, WritingSystem::Other("Adlm".parse().unwrap()));
        let legacy: WritingSystem = serde_json::from_str(r#"{"Other":"Adlam"}"#).unwrap();
        assert_eq!(legacy, code);
        let spaced: WritingSystem = serde_json::from_str(r#"{"Other":"Hanifi Rohingya"}"#).unwrap();
        assert_eq!(spaced, WritingSystem::Other("Rohg".parse().unwrap()));
        let error = serde_json::from_str::<WritingSystem>(r#"{"Other":"Klingon"}"#)
            .expect_err("Klingon is not in Unicode, so no code can be inferred");
        assert!(error.to_string().contains("Klingon"), "{error}");
    }
}
