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
    /// Matches `word` (case-insensitively) against the headword, the recorded
    /// spellings, and the inflected forms, reporting the headword together
    /// with the dialect and grammatical category of the matched form.
    pub fn match_word(&self, word: &str) -> Option<LexemeMatch> {
        let needle = word.to_lowercase();

        if self.headword.to_lowercase() == needle {
            return Some(self.matched(None));
        }

        for spelling in &self.spellings {
            if spelling.form.to_lowercase() == needle {
                return Some(self.matched(spelling.dialect.clone()));
            }
        }

        for inflection in &self.inflections {
            if inflection.form.to_lowercase() == needle {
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

#[cfg(test)]
mod tests {
    use super::Lexeme;
    use crate::language::{GrammaticalCategory, Inflection, LanguageTag, Spelling};

    #[test]
    fn lexemes_match_headwords_spellings_and_inflections() {
        let lexeme = Lexeme {
            headword: "color".to_string(),
            language: LanguageTag("en".to_string()),
            spellings: vec![Spelling {
                form: "colour".to_string(),
                dialect: Some(LanguageTag("en-GB".to_string())),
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
            Some(LanguageTag("en-GB".to_string()))
        );

        let inflected = lexeme
            .match_word("colored")
            .expect("expected an inflection");
        assert_eq!(inflected.headword, "color");
        assert_eq!(inflected.category, Some(GrammaticalCategory::PastTense));
        assert_eq!(inflected.dialect, None);

        assert!(lexeme.match_word("shade").is_none());
    }
}
