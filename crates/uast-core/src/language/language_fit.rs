use serde::{Deserialize, Serialize};
use std::fmt;

use crate::language::{FitTerms, LanguageTag};

use super::fit_terms::grouped_ppm;

/// One catalogue language's fit for one scored passage, with the terms it was
/// computed from.
///
/// `fit_ppm` is FF-4's value in parts per million of the best possible fit, and
/// `terms` is the evidence it was computed from, so every reported fit equals
/// FF-4 applied to the terms beside it (FF-9). A fit is about a catalogue
/// language, whose code is a [`LanguageTag`]; a resolved family-to-dialect path
/// is not carried here because no term votes on it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LanguageFit {
    /// The catalogue language this fit is for.
    pub language: LanguageTag,
    /// The fit in parts per million, `0..=1_000_000`.
    pub fit_ppm: u32,
    /// The terms `fit_ppm` was computed from.
    pub terms: FitTerms,
}

impl fmt::Display for LanguageFit {
    /// `en 521_087ppm [script 2_033, orthography 1_000_000, lexicon 421_429, grammar —]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {}ppm {}",
            self.language,
            grouped_ppm(self.fit_ppm),
            self.terms
        )
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageFit;
    use crate::language::FitTerms;

    #[test]
    fn display_writes_the_tag_fit_and_each_term() {
        let fit = LanguageFit {
            language: "en".parse().expect("a language tag"),
            fit_ppm: 521_087,
            terms: FitTerms {
                script: Some(2_033),
                orthography: Some(1_000_000),
                lexicon: Some(421_429),
                grammar: None,
            },
        };
        assert_eq!(
            fit.to_string(),
            "en 521_087ppm [script 2_033, orthography 1_000_000, lexicon 421_429, grammar —]"
        );
    }

    #[test]
    fn a_fit_round_trips_through_serde() {
        let fit = LanguageFit {
            language: "de".parse().expect("a language tag"),
            fit_ppm: 481_933,
            terms: FitTerms {
                script: Some(2_033),
                orthography: Some(1_000_000),
                lexicon: Some(333_333),
                grammar: None,
            },
        };
        let json = serde_json::to_string(&fit).expect("serialize");
        let decoded: LanguageFit = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, fit);
        assert!(json.contains("\"grammar\":null"), "{json}");
    }
}
