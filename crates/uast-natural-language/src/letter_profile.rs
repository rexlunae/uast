//! Each catalogue language's orthographic profile: the letters it writes.
//!
//! The orthography term `phi_ortho` asks, for every letter of the scored
//! passage, whether the language writes that letter. A script's inventory is
//! not the answer: English and German both write Latin, and `ü`, `ö` and `ß`
//! are letters German writes and English does not. The profile is therefore
//! the language's own alphabet — the Latin base `a`–`z` narrowed by nothing
//! and widened by the language's diacritics — and, for scripts with a single
//! claimant or a recorded alphabet, that alphabet.
//!
//! The table is data and its completeness is a measured property of the
//! scorer, not an assumption: a language whose alphabet is not listed widens
//! to its script's letters, which is honest but uninformative, and a language
//! listed with its extras narrows to them.

use uast_core::{Language, LanguageTag, WritingSystem};

/// A language's alphabet, asked letter by letter.
pub(crate) struct LetterProfile;

/// The Latin alphabet every language written in Latin writes.
const LATIN_BASE: &str = "abcdefghijklmnopqrstuvwxyz";

/// The letters a Latin-writing language writes beyond [`LATIN_BASE`].
const LATIN_EXTRAS: &[(&str, &str)] = &[
    ("af", "âêëéèîïôûü"),
    ("az", "çəğıöşü"),
    ("ca", "àçéèíïòóúü"),
    ("cs", "áčďéěíňóřšťúůýž"),
    ("cy", "âêîôûŵŷ"),
    ("da", "æøåé"),
    ("de", "äöüß"),
    ("eo", "ĉĝĥĵŝŭ"),
    ("es", "áéíóúüñ"),
    ("et", "äöõüšž"),
    ("eu", "ñ"),
    ("fi", "åäöšž"),
    ("fr", "àâæçéèêëîïôœùûüÿ"),
    ("ga", "áéíóú"),
    ("gag", "äçêıöşţțü"),
    ("gl", "áéíóúüñ"),
    ("hr", "čćđšž"),
    ("hu", "áéíóöőúüű"),
    ("is", "áðéíóúýþæö"),
    ("it", "àèéìíîòóùú"),
    ("lt", "ąčęėįšųūž"),
    ("lv", "āčēģīķļņšūž"),
    ("nb", "æøåé"),
    ("nl", "àáâäèéëïíîöóôúûü"),
    ("pl", "ąćęłńóśźż"),
    ("pt", "áâãàçéêíóôõúü"),
    ("ro", "ăâîșțşţ"),
    ("sk", "áäčďéíĺľňóôŕšťúýž"),
    ("sl", "čšž"),
    ("sq", "çë"),
    ("sv", "åäöé"),
    ("tr", "çğıöşüâîû"),
    (
        "vi",
        "ăâđêôơưàảãáạằẳẵắặầẩẫấậèẻẽéẹềểễếệìỉĩíịòỏõóọồổỗốộờởỡớợùủũúụừửữứựỳỷỹýỵ",
    ),
];

/// The Cyrillic alphabet of the languages whose letter inventory is recorded.
///
/// A language not listed here is taken to write every Cyrillic letter, which
/// over-credits it against a language whose alphabet is narrower; the listed
/// alphabets are what make Russian, Ukrainian and the rest separable.
const CYRILLIC_ALPHABETS: &[(&str, &str)] = &[
    ("ba", "абвгғдҙеёжзийкҡлмнңоөпрсҫтуүфхһцчшщъыьэәюя"),
    ("be", "абвгдеёжзійклмнопрстуўфхцчшыьэюя"),
    ("bg", "абвгдежзийклмнопрстуфхцчшщъьюя"),
    ("kk", "аәбвгғдеёжзийкқлмнңоөпрстуұүфхһцчшщъыіьэюя"),
    ("ky", "абвгдеёжзийклмнңоөпрстуүфхцчшщъыьэюя"),
    ("mk", "абвгдѓежзѕијклљмнњопрстќуфхцчџш"),
    ("mn", "абвгдеёжзийклмноөпрстуүфхцчшщъыьэюя"),
    ("ru", "абвгдеёжзийклмнопрстуфхцчшщъыьэюя"),
    ("sr", "абвгдђежзијклљмнњопрстћуфхцчџш"),
    ("tt", "аәбвгдеёжҗзийклмнңоөпрстуүфхһцчшщъыьэюя"),
    ("uk", "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя"),
];

/// The Greek alphabet, with the final sigma and the accented forms.
const GREEK_ALPHABET: &str = "αβγδεζηθικλμνξοπρστυφχψωάέήίόύώϊϋΐΰς";

impl LetterProfile {
    /// Whether `language` writes `letter`.
    ///
    /// A letter whose script the language does not claim is not written by it,
    /// whatever the script's other languages write. Within a claimed script
    /// the language's own alphabet decides: Latin narrows to `a`–`z` plus the
    /// language's extras, Cyrillic and Greek to a recorded alphabet where one
    /// is listed, and every other script to the letters the script itself
    /// allows.
    pub(crate) fn writes(language: &Language, letter: char) -> bool {
        let Some(system) = WritingSystem::of(letter) else {
            return false;
        };
        if language.script(&system).is_none() {
            return false;
        }
        let base = base_tag(&language.code);
        if system == WritingSystem::Latin && letter == 'İ' {
            return matches!(base, "tr" | "az" | "gag" | "crh");
        }
        let mut lower = letter.to_lowercase();
        let Some(folded) = lower.next() else {
            return false;
        };
        if lower.next().is_some() {
            return false;
        }
        match system {
            WritingSystem::Latin => {
                LATIN_BASE.contains(folded)
                    || LATIN_EXTRAS
                        .iter()
                        .find(|(code, _)| *code == base)
                        .is_some_and(|(_, extras)| extras.contains(folded))
            }
            WritingSystem::Cyrillic => CYRILLIC_ALPHABETS
                .iter()
                .find(|(code, _)| *code == base)
                .is_none_or(|(_, alphabet)| alphabet.contains(folded)),
            WritingSystem::Greek => base != "el" || GREEK_ALPHABET.contains(folded),
            _ => true,
        }
    }
}

/// The base language of `tag`: `de` for both `de` and `de-AT`.
fn base_tag(tag: &LanguageTag) -> &str {
    tag.as_str().split('-').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::LetterProfile;
    use crate::Catalog;
    use uast_core::LanguageTag;

    fn language(code: &str) -> uast_core::Language {
        let tag: LanguageTag = code.parse().expect("a language tag");
        Catalog::builtin()
            .language(&tag)
            .unwrap_or_else(|| panic!("{code} is in the catalogue"))
            .clone()
    }

    #[test]
    fn german_writes_the_letters_english_does_not() {
        let english = language("en");
        let spanish = language("es");
        let german = language("de");
        for letter in ['ä', 'ö', 'ü', 'ß'] {
            assert!(LetterProfile::writes(&german, letter), "{letter}");
            assert!(!LetterProfile::writes(&english, letter), "{letter}");
        }
        assert!(LetterProfile::writes(&spanish, 'ü'));
        assert!(!LetterProfile::writes(&spanish, 'ß'));
        assert!(!LetterProfile::writes(&spanish, 'ö'));
        for letter in ['b', 'e', 'r', 'm', 'g', 'l', 'i', 'c', 'h'] {
            assert!(LetterProfile::writes(&english, letter), "{letter}");
        }
    }

    #[test]
    fn a_script_the_language_does_not_claim_is_never_written() {
        let english = language("en");
        let russian = language("ru");
        assert!(!LetterProfile::writes(&english, 'ж'));
        assert!(LetterProfile::writes(&russian, 'ж'));
        assert!(
            !LetterProfile::writes(&russian, 'a'),
            "Russian claims no Latin"
        );
        let japanese = language("ja");
        assert!(LetterProfile::writes(&japanese, 'こ'));
        assert!(LetterProfile::writes(&japanese, 'あ'));
        assert!(!LetterProfile::writes(&japanese, 'a'));
        let korean = language("ko");
        assert!(LetterProfile::writes(&korean, '한'));
    }

    #[test]
    fn recorded_cyrillic_and_greek_alphabets_are_narrower_than_the_script() {
        let russian = language("ru");
        let ukrainian = language("uk");
        assert!(LetterProfile::writes(&russian, 'я'));
        assert!(!LetterProfile::writes(&russian, 'ї'));
        assert!(LetterProfile::writes(&ukrainian, 'ї'));
        assert!(!LetterProfile::writes(&ukrainian, 'ы'));
        let greek = language("el");
        assert!(LetterProfile::writes(&greek, 'ω'));
        assert!(LetterProfile::writes(&greek, 'ς'));
        assert!(!LetterProfile::writes(&greek, 'a'));
    }

    #[test]
    fn bashkir_and_tatar_profiles_include_their_native_cyrillic_letters() {
        let bashkir = language("ba");
        for letter in "Башҡорт".chars() {
            assert!(LetterProfile::writes(&bashkir, letter), "ba: {letter}");
        }
        for letter in "ғҙҡңөҫүһә".chars() {
            assert!(LetterProfile::writes(&bashkir, letter), "ba: {letter}");
        }
        let tatar = language("tt");
        for letter in "Сәлам".chars() {
            assert!(LetterProfile::writes(&tatar, letter), "tt: {letter}");
        }
        for letter in "әҗңөүһ".chars() {
            assert!(LetterProfile::writes(&tatar, letter), "tt: {letter}");
        }
    }

    #[test]
    fn dotted_capital_i_belongs_to_turkish_and_azerbaijani_not_english() {
        let turkish = language("tr");
        let azerbaijani = language("az");
        let gagauz = language("gag");
        let karakalpak = language("kaa");
        let english = language("en");
        let german = language("de");
        assert!(LetterProfile::writes(&turkish, 'İ'));
        assert!(LetterProfile::writes(&azerbaijani, 'İ'));
        assert!(LetterProfile::writes(&gagauz, 'İ'));
        assert!(!LetterProfile::writes(&gagauz, 'ğ'));
        assert!(LetterProfile::writes(&karakalpak, 'I'));
        assert!(!LetterProfile::writes(&karakalpak, 'İ'));
        for letter in "kiyat".chars().chain("KİYAT".chars()) {
            assert!(LetterProfile::writes(&gagauz, letter), "gag: {letter}");
        }
        assert!(!LetterProfile::writes(&english, 'İ'));
        assert!(!LetterProfile::writes(&german, 'İ'));
    }
}
