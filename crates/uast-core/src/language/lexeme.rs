use crate::language::{Inflection, LanguageTag, LexemeMatch, Spelling};
use serde::{Deserialize, Serialize};

/// A dictionary entry: a headword with its regional spellings and inflected
/// forms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lexeme {
    pub headword: String,
    pub language: LanguageTag,
    pub spellings: Vec<Spelling>,
    pub inflections: Vec<Inflection>,
}

impl Lexeme {
    /// Matches `word` (case-folded) against the headword, the recorded
    /// spellings, and the inflected forms, reporting the headword together
    /// with the dialect and grammatical category of the matched form.
    pub fn match_word(&self, word: &str) -> Option<LexemeMatch> {
        let needle = fold_case(word, &self.language);

        if fold_case(&self.headword, &self.language) == needle {
            return Some(self.matched(None));
        }

        for spelling in &self.spellings {
            if fold_case(&spelling.form, &self.language) == needle {
                return Some(self.matched(spelling.dialect.clone()));
            }
        }

        for inflection in &self.inflections {
            if fold_case(&inflection.form, &self.language) == needle {
                return Some(LexemeMatch {
                    headword: self.headword.clone(),
                    language: self.language.clone(),
                    dialect: inflection.dialect.clone(),
                    features: inflection.features.clone(),
                });
            }
        }

        None
    }

    fn matched(&self, dialect: Option<LanguageTag>) -> LexemeMatch {
        LexemeMatch {
            headword: self.headword.clone(),
            language: self.language.clone(),
            dialect,
            features: Vec::new(),
        }
    }
}

/// Folds text for caseless comparison with Unicode full case folding, so the
/// German sharp s matches "ss" and ligatures match their letters. Turkish and
/// Azerbaijani use the Turkic folding, where dotted İ folds to i and dotless I
/// folds to ı.
fn fold_case(text: &str, language: &LanguageTag) -> String {
    let mapper = icu_casemap::CaseMapper::new();
    if is_turkic(language) {
        mapper.fold_turkic_string(text).into_owned()
    } else {
        mapper.fold_string(text).into_owned()
    }
}

fn is_turkic(language: &LanguageTag) -> bool {
    let primary = language.as_str().split('-').next().unwrap_or_default();
    primary.eq_ignore_ascii_case("tr") || primary.eq_ignore_ascii_case("az")
}

#[cfg(test)]
mod tests {
    use super::Lexeme;
    use crate::language::{GrammaticalCategory, Inflection, LanguageTag, Spelling};

    #[test]
    fn lexemes_match_headwords_spellings_and_inflections() {
        let lexeme = Lexeme {
            headword: "color".to_string(),
            language: "en".parse::<LanguageTag>().expect("valid language tag"),
            spellings: vec![Spelling {
                form: "colour".to_string(),
                dialect: Some("en-GB".parse::<LanguageTag>().expect("valid language tag")),
            }],
            inflections: vec![Inflection::of(
                "colored",
                GrammaticalCategory::PastTense,
                None,
            )],
        };

        assert_eq!(
            lexeme.match_word("color").map(|matched| matched.headword),
            Some("color".to_string())
        );
        assert_eq!(
            lexeme.match_word("Colour").unwrap().dialect,
            Some("en-GB".parse::<LanguageTag>().expect("valid language tag"))
        );

        let inflected = lexeme
            .match_word("colored")
            .expect("expected an inflection");
        assert_eq!(inflected.headword, "color");
        assert_eq!(
            inflected.features,
            GrammaticalCategory::PastTense.features()
        );
        assert_eq!(inflected.dialect, None);

        assert!(lexeme.match_word("shade").is_none());
    }

    #[test]
    fn lexemes_case_fold_unicode_specials() {
        let lexeme = Lexeme {
            headword: "straße".to_string(),
            language: "de".parse::<LanguageTag>().expect("valid language tag"),
            spellings: vec![Spelling {
                form: "STRASSE".to_string(),
                dialect: Some("de-CH".parse::<LanguageTag>().expect("valid language tag")),
            }],
            inflections: vec![],
        };

        assert!(lexeme.match_word("STRASSE").is_some());
        assert!(lexeme.match_word("Straße").is_some());
        assert!(lexeme.match_word("strasse").is_some());
    }

    #[test]
    fn turkish_lexemes_fold_dotted_and_dotless_i() {
        let lexeme = Lexeme {
            headword: "istanbul".to_string(),
            language: "tr".parse::<LanguageTag>().expect("valid language tag"),
            spellings: vec![],
            inflections: vec![],
        };

        assert!(lexeme.match_word("İSTANBUL").is_some());
        assert!(lexeme.match_word("ISTANBUL").is_none());

        let english = Lexeme {
            language: "en".parse::<LanguageTag>().expect("valid language tag"),
            ..lexeme
        };
        assert!(english.match_word("ISTANBUL").is_some());
    }

    #[test]
    fn lexemes_fold_scripts_beyond_latin() {
        let lexeme = Lexeme {
            headword: "σοφία".to_string(),
            language: "el".parse::<LanguageTag>().expect("valid language tag"),
            spellings: vec![],
            inflections: vec![],
        };

        assert!(lexeme.match_word("ΣΟΦΊΑ").is_some());
    }
}
