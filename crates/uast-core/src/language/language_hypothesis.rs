//! Ranked language hypotheses for ambiguous text.
//!
//! Some text cannot be resolved to one language without assumptions: Latin is
//! written by English, Spanish, Indonesian and many others, and a single word
//! may be a headword in more than one of them. Rather than pick a winner and
//! present it as a fact, the parser reports every viable candidate with the
//! evidence behind it, in rank order, so a caller can choose under its own
//! encoding assumptions or decline to decide.
//!
//! A hypothesis carries no score of its own (FF-7): the one number the analysis
//! reports is the graded fit vector, `NaturalLanguageAnalysis::fits`, and a
//! second, differently normalized share beside it is the defect the graded
//! score replaces. The order of the list is the ranking.

use crate::language::{HypothesisRationale, LanguagePath, LanguageTag};
use serde::{Deserialize, Serialize};

/// One language a text might be written in, with the evidence for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageHypothesis {
    /// The resolved family-to-language-to-dialect path.
    pub path: LanguagePath,
    /// Lexicon matches that voted for this language.
    pub lexicon_matches: usize,
    /// Characters in this language's scripts.
    pub script_characters: usize,
    /// Why this hypothesis is offered.
    pub rationale: HypothesisRationale,
}

impl LanguageHypothesis {
    /// Whether evidence selected this hypothesis without a known conflict.
    /// Defaults and conflicting hypotheses are still reported as candidates,
    /// but are not findings.
    pub fn is_finding(&self) -> bool {
        !matches!(
            self.rationale,
            HypothesisRationale::SharedScript | HypothesisRationale::ConflictingEvidence
        )
    }

    /// A language tag for this hypothesis.
    pub fn tag(&self) -> &LanguageTag {
        &self.path.language.code
    }
}

#[cfg(test)]
mod tests {
    use super::{HypothesisRationale, LanguageHypothesis};
    use crate::language::{Language, LanguageFamily, LanguagePath, LanguageTag};

    fn hypothesis(rationale: HypothesisRationale) -> LanguageHypothesis {
        LanguageHypothesis {
            path: LanguagePath {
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
            },
            lexicon_matches: 0,
            script_characters: 0,
            rationale,
        }
    }

    #[test]
    fn only_defaulted_hypotheses_are_not_findings() {
        assert!(hypothesis(HypothesisRationale::Lexicon).is_finding());
        assert!(hypothesis(HypothesisRationale::UniqueScript).is_finding());
        assert!(!hypothesis(HypothesisRationale::SharedScript).is_finding());
        assert!(!hypothesis(HypothesisRationale::ConflictingEvidence).is_finding());
    }

    #[test]
    fn a_hypothesis_names_its_language_and_carries_no_score() {
        assert_eq!(
            hypothesis(HypothesisRationale::Lexicon).tag().as_str(),
            "en"
        );
        // FF-7: the one number an analysis reports is its graded fit vector,
        // so a hypothesis serializes with no confidence field at all.
        let json = serde_json::to_string(&hypothesis(HypothesisRationale::Lexicon))
            .expect("expected serialization");
        assert!(!json.contains("confidence"), "{json}");
    }
}
