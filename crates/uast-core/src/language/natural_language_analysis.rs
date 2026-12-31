use crate::Document;
use crate::language::{GradedLanguageId, LanguageHypothesis, LanguagePath, WordOccurrence};
use serde::{Deserialize, Serialize};

/// The result of parsing text as natural language: the tokenized text, the
/// language path resolved down from a family, and every word occurrence with
/// its lexeme metadata.
///
/// `hypotheses` holds every viable language in rank order, and `fits` holds
/// the graded fit of every language the passage has evidence for: the one
/// number the analysis reports (FF-7). `path` is the top-ranked one, kept for
/// callers that want a single answer; where the text is genuinely ambiguous
/// the caller should consult `fits` and [`is_decided`](Self::is_decided)
/// rather than trust `path`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NaturalLanguageAnalysis {
    pub text: Document,
    pub path: Option<LanguagePath>,
    pub words: Vec<WordOccurrence>,
    /// Ranked candidates, best first. Empty when no language can be offered at
    /// all, as for empty input.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hypotheses: Vec<LanguageHypothesis>,
    /// The graded fits of the passage (FF-7): every language with a fit above
    /// zero, highest first, with the terms behind each fit.
    pub fits: GradedLanguageId,
}

impl NaturalLanguageAnalysis {
    /// The best-ranked hypothesis, if any.
    pub fn best(&self) -> Option<&LanguageHypothesis> {
        self.hypotheses.first()
    }

    /// Whether the text resolves to one language (FF-6, FF-7).
    ///
    /// True when the graded leader clears the absolute floor and the margin
    /// over the runner-up, which is the decision [`GradedLanguageId`]
    /// derives. A caller that needs a definite answer should check this — or
    /// read [`fits.decided_language()`](GradedLanguageId::decided_language) —
    /// rather than reading `path`, which is a ranking and not a claim.
    pub fn is_decided(&self) -> bool {
        self.fits.is_decided()
    }
}

#[cfg(test)]
mod tests {
    use super::NaturalLanguageAnalysis;
    use crate::language::writing::{CharacterOccurrence, WritingSystem};
    use crate::language::{FitTerms, GradedLanguageId, LanguagePath, WordOccurrence};
    use crate::{Document, Language, LanguageFamily, LanguageTag, LexemeMatch, Uast};

    fn tag(code: &str) -> LanguageTag {
        code.parse().expect("a valid language tag")
    }

    fn terms(script: u32, orthography: u32, lexicon: u32) -> FitTerms {
        FitTerms {
            script: Some(script),
            orthography: Some(orthography),
            lexicon: Some(lexicon),
            grammar: None,
        }
    }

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
            fits: GradedLanguageId::from_terms(&[(tag("en"), terms(2_033, 1_000_000, 333_333))]),
        };

        let json = serde_json::to_string(&Uast::NaturalLanguage(analysis.clone()))
            .expect("expected serialization");
        let decoded = serde_json::from_str::<Uast>(&json).expect("expected deserialization");

        assert_eq!(decoded, Uast::NaturalLanguage(analysis));
    }

    /// FF-7: the decision is the graded fits' decision, not a relative margin
    /// over a second score beside it.
    #[test]
    fn the_decision_is_the_graded_fit_decision() {
        let decided = GradedLanguageId::from_terms(&[
            (tag("de"), terms(2_033, 1_000_000, 333_333)),
            (tag("es"), terms(2_033, 823_529, 0)),
        ]);
        assert!(decided.is_decided());
        assert_eq!(decided.decided_language(), Some(&tag("de")));
        // Above the floor but inside the margin, and below the floor with no
        // rival at all: neither is a decision.
        let close = GradedLanguageId::from_terms(&[
            (tag("en"), terms(2_033, 1_000_000, 650_000)),
            (tag("de"), terms(2_033, 1_000_000, 550_000)),
        ]);
        assert!(!close.is_decided());
        let low = GradedLanguageId::from_terms(&[(tag("de"), terms(2_033, 1_000_000, 0))]);
        assert!(!low.is_decided());
        for graded in [decided, close, low] {
            let analysis = NaturalLanguageAnalysis {
                text: Document::new("colour".to_string()),
                path: None,
                words: Vec::new(),
                hypotheses: Vec::new(),
                fits: graded,
            };
            assert_eq!(analysis.is_decided(), analysis.fits.is_decided());
        }
    }
}
