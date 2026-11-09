use crate::Document;
use crate::language::{LanguageHypothesis, LanguagePath, WordOccurrence};
use serde::{Deserialize, Serialize};

/// The result of parsing text as natural language: the tokenized text, the
/// language path resolved down from a family, and every word occurrence with
/// its lexeme metadata.
///
/// `hypotheses` holds every viable language with its confidence. `path` is the
/// highest-confidence one, kept for callers that want a single answer; where
/// the text is genuinely ambiguous the hypotheses are close together and the
/// caller should consult them rather than trust `path`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NaturalLanguageAnalysis {
    pub text: Document,
    pub path: Option<LanguagePath>,
    pub words: Vec<WordOccurrence>,
    /// Ranked candidates, highest confidence first. Empty when no language
    /// can be offered at all, as for empty input.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hypotheses: Vec<LanguageHypothesis>,
}

impl NaturalLanguageAnalysis {
    /// The highest-confidence hypothesis, if any.
    pub fn best(&self) -> Option<&LanguageHypothesis> {
        self.hypotheses.first()
    }

    /// Whether the text resolves to one language without assumption.
    ///
    /// True when the leading hypothesis is a finding and no rival is within
    /// [`contest_margin`](Self::contest_margin). A caller that needs a
    /// definite answer should check this rather than reading `path`.
    pub fn is_decided(&self) -> bool {
        let Some(best) = self.best() else {
            return false;
        };
        best.is_finding()
            && self.hypotheses.get(1).is_none_or(|next| {
                best.confidence_ppm.saturating_sub(next.confidence_ppm)
                    >= Self::contest_margin_ppm()
            })
    }

    /// How close a rival must be to the leader, in parts per million, for the
    /// result to count as contested.
    pub fn contest_margin_ppm() -> u32 {
        200_000
    }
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
                    code: "en".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::IndoEuropean,
                    lineage: Vec::new(),
                    dialects: Vec::new(),
                    scripts: Vec::new(),
                },
                dialect: None,
            }),
            words: vec![WordOccurrence {
                word: "colour".to_string(),
                lexeme: Some(LexemeMatch {
                    headword: "color".to_string(),
                    language: "en".parse::<LanguageTag>().expect("valid language tag"),
                    dialect: Some("en-GB".parse::<LanguageTag>().expect("valid language tag")),
                    features: Vec::new(),
                }),
                characters: vec![CharacterOccurrence {
                    character: "c".to_string(),
                    system: Some(WritingSystem::Latin),
                    matched: None,
                }],
            }],
            hypotheses: Vec::new(),
        };

        let json = serde_json::to_string(&Uast::NaturalLanguage(analysis.clone()))
            .expect("expected serialization");
        let decoded = serde_json::from_str::<Uast>(&json).expect("expected deserialization");

        assert_eq!(decoded, Uast::NaturalLanguage(analysis));
    }
}
