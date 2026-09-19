use crate::Document;
use crate::language::{LanguagePath, WordOccurrence};
use serde::{Deserialize, Serialize};

/// The result of parsing text as natural language: the tokenized text, the
/// language path resolved down from a family, and every word occurrence with
/// its lexeme metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NaturalLanguageAnalysis {
    pub text: Document,
    pub path: Option<LanguagePath>,
    pub words: Vec<WordOccurrence>,
}

#[cfg(test)]
mod tests {
    use super::NaturalLanguageAnalysis;
    use crate::language::writing::{CharacterOccurrence, WritingSystem};
    use crate::language::{LanguagePath, WordOccurrence};
    use crate::{Document, Language, LanguageFamily, LanguageTag, LexemeMatch, Uast};

    #[test]
    fn analyses_roundtrip_through_serde() {
        let analysis = NaturalLanguageAnalysis {
            text: Document::new("colour".to_string()),
            path: Some(LanguagePath {
                family: LanguageFamily::IndoEuropean,
                language: Language {
                    name: "English".to_string(),
                    code: LanguageTag("en".to_string()),
                    family: LanguageFamily::IndoEuropean,
                    dialects: Vec::new(),
                    scripts: Vec::new(),
                },
                dialect: None,
            }),
            words: vec![WordOccurrence {
                word: "colour".to_string(),
                lexeme: Some(LexemeMatch {
                    headword: "color".to_string(),
                    language: LanguageTag("en".to_string()),
                    dialect: Some(LanguageTag("en-GB".to_string())),
                    category: None,
                }),
                characters: vec![CharacterOccurrence {
                    character: "c".to_string(),
                    system: Some(WritingSystem::Latin),
                    matched: None,
                }],
            }],
        };

        let json = serde_json::to_string(&Uast::NaturalLanguage(analysis.clone()))
            .expect("expected serialization");
        let decoded = serde_json::from_str::<Uast>(&json).expect("expected deserialization");

        assert_eq!(decoded, Uast::NaturalLanguage(analysis));
    }
}
