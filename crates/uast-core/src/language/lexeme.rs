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
        let needle = fold_case(word);

        if fold_case(&self.headword) == needle {
            return Some(self.matched(None));
        }

        for spelling in &self.spellings {
            if fold_case(&spelling.form) == needle {
                return Some(self.matched(spelling.dialect.clone()));
            }
        }

        for inflection in &self.inflections {
            if fold_case(&inflection.form) == needle {
                return Some(LexemeMatch {
                    headword: self.headword.clone(),
                    language: self.language.clone(),
                    dialect: inflection.dialect.clone(),
                    category: Some(inflection.category.clone()),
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
            category: None,
        }
    }
}

/// Folds text for caseless comparison: lowercases, then applies the common
/// Unicode special-casing expansions that plain lowercasing misses, such as
/// the German sharp s and the standard ligatures.
fn fold_case(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());

    for character in text.to_lowercase().chars() {
        match character {
            'ß' => folded.push_str("ss"),
            'ﬁ' => folded.push_str("fi"),
            'ﬂ' => folded.push_str("fl"),
            'ﬃ' => folded.push_str("ffi"),
            'ﬄ' => folded.push_str("ffl"),
            'ﬅ' | 'ﬆ' => folded.push_str("st"),
            other => folded.push(other),
        }
    }

    folded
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
            inflections: vec![Inflection {
                form: "colored".to_string(),
                category: GrammaticalCategory::PastTense,
                dialect: None,
            }],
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
        assert_eq!(inflected.category, Some(GrammaticalCategory::PastTense));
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
}
