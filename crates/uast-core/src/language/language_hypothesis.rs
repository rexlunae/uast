//! Ranked language hypotheses for ambiguous text.
//!
//! Some text cannot be resolved to one language without assumptions: Latin is
//! written by English, Spanish, Indonesian and many others, and a single word
//! may be a headword in more than one of them. Rather than pick a winner and
//! present it as a fact, the parser reports every viable candidate with the
//! evidence behind it and a normalized confidence, so a caller can choose
//! under its own encoding assumptions or decline to decide.

use crate::language::{HypothesisRationale, LanguagePath, LanguageTag};
use serde::{Deserialize, Serialize};

/// One language a text might be written in, with the evidence for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageHypothesis {
    /// The resolved family-to-language-to-dialect path.
    pub path: LanguagePath,
    /// Normalized weight in `0.0..=1.0`; the hypotheses sum to 1.0.
    ///
    /// This is a relative score, not a calibrated probability. It is stored
    /// as parts per million so the enclosing `Uast` retains `Eq`.
    pub confidence_ppm: u32,
    /// Lexicon matches that voted for this language.
    pub lexicon_matches: usize,
    /// Characters in this language's scripts.
    pub script_characters: usize,
    /// Why this hypothesis is offered.
    pub rationale: HypothesisRationale,
}

impl LanguageHypothesis {
    /// Normalized confidence in `0.0..=1.0`.
    pub fn confidence(&self) -> f64 {
        f64::from(self.confidence_ppm) / 1_000_000.0
    }

    /// Records a normalized confidence.
    pub fn with_confidence(mut self, confidence: f64) -> Self {
        let clamped = confidence.clamp(0.0, 1.0);
        self.confidence_ppm = (clamped * 1_000_000.0).round() as u32;
        self
    }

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
            confidence_ppm: 500_000,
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
    fn confidence_round_trips_through_ppm() {
        let h = hypothesis(HypothesisRationale::Lexicon).with_confidence(0.75);
        assert!((h.confidence() - 0.75).abs() < 1e-6);
        assert_eq!(
            hypothesis(HypothesisRationale::Lexicon).tag().as_str(),
            "en"
        );
    }
}
