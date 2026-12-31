use serde::{Deserialize, Serialize};
use std::fmt;

use crate::language::{FitTerms, LanguageFit, LanguageTag};

use super::fit_terms::grouped_ppm;

/// The weight of the script term (FF-1), private to this crate: a consumer
/// aggregates terms and hands them to [`GradedLanguageId::from_terms`], and can
/// neither read nor replace the weights.
const SCRIPT_WEIGHT: u64 = 200_000;
/// The weight of the orthography term (FF-1).
const ORTHOGRAPHY_WEIGHT: u64 = 300_000;
/// The weight of the lexicon term (FF-1).
const LEXICON_WEIGHT: u64 = 400_000;
/// The weight of the grammar term (FF-1); absent from a v1 score (FF-8).
const GRAMMAR_WEIGHT: u64 = 100_000;

/// The absolute fit a leader needs before it is a decision (FF-6).
const DECISION_FLOOR_PPM: u32 = 460_000;
/// How far the leader must clear the runner-up before it is a decision (FF-6).
const DECISION_MARGIN_PPM: u32 = 100_000;

/// The largest fit the scale can express.
const MAXIMUM_FIT_PPM: u32 = 1_000_000;

/// Ordered per-language fits for one scored passage, and the decision derived
/// from them.
///
/// `fits` holds every catalogue language whose fit is above zero, sorted by
/// fit descending and then by tag ascending — a total order, so the result
/// never depends on catalogue order (FF-5). Nothing is thresholded away: a
/// language that fits slightly is listed beside the leader. The decision is
/// derived from `fits` on every call and never stored, because a stored flag
/// beside the fits it derives from would be two representations of one fact
/// (FF-6).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GradedLanguageId {
    /// The per-language fits, highest first; empty when no language fitted
    /// above zero.
    pub fits: Vec<LanguageFit>,
}

impl GradedLanguageId {
    /// FF-4 and FF-5 applied to already-aggregated terms: each fit is computed
    /// here, from this crate's private weights (FF-1), and only fits above zero
    /// are kept, in FF-5's order. Empty or all-`None` input has no fits.
    ///
    /// The evidence set is the set of terms that are `Some` in every entry, so
    /// a constructed value never carries a per-language availability difference
    /// and a `None` is never turned into `Some(0)` (FF-3). Each entry's terms,
    /// restricted to that set, are stored beside the fit computed from them
    /// (FF-9). A repeated tag is scored once, from its last entry. The
    /// constructor is total and cannot panic.
    pub fn from_terms(terms: &[(LanguageTag, FitTerms)]) -> GradedLanguageId {
        // A repeated tag is one language, and its last entry is the one scored.
        let mut unique: Vec<(&LanguageTag, FitTerms)> = Vec::new();
        for (tag, fit_terms) in terms {
            match unique.iter_mut().find(|(seen, _)| *seen == tag) {
                Some((_, slot)) => *slot = *fit_terms,
                None => unique.push((tag, *fit_terms)),
            }
        }
        if unique.is_empty() {
            return GradedLanguageId { fits: Vec::new() };
        }
        let script = unique.iter().all(|(_, t)| t.script.is_some());
        let orthography = unique.iter().all(|(_, t)| t.orthography.is_some());
        let lexicon = unique.iter().all(|(_, t)| t.lexicon.is_some());
        let grammar = unique.iter().all(|(_, t)| t.grammar.is_some());
        let available = |present: bool, weight: u64| if present { weight } else { 0 };
        let active_weight = available(script, SCRIPT_WEIGHT)
            + available(orthography, ORTHOGRAPHY_WEIGHT)
            + available(lexicon, LEXICON_WEIGHT)
            + available(grammar, GRAMMAR_WEIGHT);
        if active_weight == 0 {
            return GradedLanguageId { fits: Vec::new() };
        }
        let mut fits = Vec::new();
        for (language, entry) in unique {
            let stored = FitTerms {
                script: entry.script.filter(|_| script),
                orthography: entry.orthography.filter(|_| orthography),
                lexicon: entry.lexicon.filter(|_| lexicon),
                grammar: entry.grammar.filter(|_| grammar),
            };
            let numerator = stored
                .script
                .map_or(0, |ppm| SCRIPT_WEIGHT * u64::from(ppm))
                + stored
                    .orthography
                    .map_or(0, |ppm| ORTHOGRAPHY_WEIGHT * u64::from(ppm))
                + stored
                    .lexicon
                    .map_or(0, |ppm| LEXICON_WEIGHT * u64::from(ppm))
                + stored
                    .grammar
                    .map_or(0, |ppm| GRAMMAR_WEIGHT * u64::from(ppm));
            // FF-4: (N + A / 2) / A, round half up, in integer arithmetic.
            let fit_ppm = ((numerator + active_weight / 2) / active_weight)
                .min(u64::from(MAXIMUM_FIT_PPM)) as u32;
            if fit_ppm > 0 {
                fits.push(LanguageFit {
                    language: language.clone(),
                    fit_ppm,
                    terms: stored,
                });
            }
        }
        fits.sort_by(|left, right| {
            right
                .fit_ppm
                .cmp(&left.fit_ppm)
                .then_with(|| left.language.cmp(&right.language))
        });
        GradedLanguageId { fits }
    }

    /// The highest fit, or the first of a tie; `None` when the passage had no
    /// evidence for any language. A leader is not a claim (EE-4).
    pub fn leader(&self) -> Option<&LanguageFit> {
        self.fits.first()
    }

    /// The leader's language, and only when [`is_decided`](Self::is_decided).
    pub fn decided_language(&self) -> Option<&LanguageTag> {
        self.is_decided().then(|| &self.fits[0].language)
    }

    /// The fit of `language`, or `0` when it is not in `fits` (FF-5).
    pub fn fit_ppm(&self, language: &LanguageTag) -> u32 {
        self.fits
            .iter()
            .find(|fit| &fit.language == language)
            .map_or(0, |fit| fit.fit_ppm)
    }

    /// FF-6: the leader reaches the absolute floor and clears the runner-up by
    /// the margin. Derived from `fits` on every call and never stored.
    pub fn is_decided(&self) -> bool {
        let Some(leader) = self.fits.first() else {
            return false;
        };
        leader.fit_ppm >= DECISION_FLOOR_PPM
            && self.fits.get(1).is_none_or(|next| {
                leader.fit_ppm.saturating_sub(next.fit_ppm) >= DECISION_MARGIN_PPM
            })
    }

    /// The absolute fit a leader needs before it is a decision: `460_000`.
    pub fn decision_floor_ppm() -> u32 {
        DECISION_FLOOR_PPM
    }

    /// How far the leader must clear the runner-up: `100_000`.
    pub fn decision_margin_ppm() -> u32 {
        DECISION_MARGIN_PPM
    }
}

impl fmt::Display for GradedLanguageId {
    /// `en 521_087ppm (decided)`, `af 333_785ppm (undecided)`, `— (no fit)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(leader) = self.fits.first() else {
            return write!(f, "— (no fit)");
        };
        let verdict = if self.is_decided() {
            "decided"
        } else {
            "undecided"
        };
        write!(
            f,
            "{} {}ppm ({verdict})",
            leader.language,
            grouped_ppm(leader.fit_ppm)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::GradedLanguageId;
    use crate::language::{FitTerms, LanguageTag};

    fn tag(code: &str) -> LanguageTag {
        code.parse().expect("a language tag")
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
    fn empty_and_evidence_free_input_has_no_fits() {
        assert!(GradedLanguageId::from_terms(&[]).fits.is_empty());
        let none = GradedLanguageId::from_terms(&[(tag("en"), FitTerms::default())]);
        assert!(none.fits.is_empty());
        assert_eq!(none.leader(), None);
        assert_eq!(none.decided_language(), None);
        assert!(!none.is_decided());
        assert_eq!(none.to_string(), "— (no fit)");
    }

    #[test]
    fn zero_fits_are_omitted_and_askable_through_fit_ppm() {
        // FF-5: a language whose rounded fit is zero is absent, and fit_ppm
        // answers 0 for it rather than the type holding a fabricated zero.
        let graded = GradedLanguageId::from_terms(&[
            (tag("en"), terms(0, 0, 0)),
            (tag("de"), terms(2_033, 1_000_000, 0)),
        ]);
        assert_eq!(graded.fits.len(), 1);
        assert_eq!(
            graded.leader().map(|fit| fit.language.clone()),
            Some(tag("de"))
        );
        assert_eq!(graded.fit_ppm(&tag("en")), 0);
        assert_eq!(graded.fit_ppm(&tag("de")), 333_785);
    }

    #[test]
    fn the_ordering_is_fit_descending_then_tag_ascending() {
        let graded = GradedLanguageId::from_terms(&[
            (tag("de"), terms(2_033, 1_000_000, 333_333)),
            (tag("es"), terms(2_033, 823_529, 0)),
            (tag("en"), terms(2_033, 764_706, 0)),
        ]);
        let order: Vec<&str> = graded
            .fits
            .iter()
            .map(|fit| fit.language.as_str())
            .collect();
        assert_eq!(order, ["de", "es", "en"]);
        assert_eq!(graded.fits[0].fit_ppm, 481_933);
        assert_eq!(graded.fits[1].fit_ppm, 274_961);
        assert_eq!(graded.fits[2].fit_ppm, 255_354);

        // A tie breaks by tag ascending, and a tied leader is not a decision.
        let tie = GradedLanguageId::from_terms(&[
            (tag("es"), terms(2_033, 1_000_000, 0)),
            (tag("af"), terms(2_033, 1_000_000, 0)),
            (tag("en"), terms(2_033, 1_000_000, 0)),
        ]);
        let tie_order: Vec<&str> = tie.fits.iter().map(|fit| fit.language.as_str()).collect();
        assert_eq!(tie_order, ["af", "en", "es"]);
        assert!(!tie.is_decided(), "a tied leader is not a decision");
        assert_eq!(tie.decided_language(), None);
        assert_eq!(tie.leader().map(|fit| fit.language.as_str()), Some("af"));
        assert_eq!(GradedLanguageId::decision_floor_ppm(), 460_000);
        assert_eq!(GradedLanguageId::decision_margin_ppm(), 100_000);
    }

    #[test]
    fn a_repeated_tag_is_scored_once_from_its_last_entry() {
        let graded = GradedLanguageId::from_terms(&[
            (tag("en"), terms(2_033, 1_000_000, 0)),
            (tag("en"), terms(2_033, 1_000_000, 750_000)),
        ]);
        assert_eq!(graded.fits.len(), 1);
        assert_eq!(graded.fits[0].fit_ppm, 667_118);
    }

    #[test]
    fn mixed_availability_scores_only_the_common_terms() {
        // FF-3: a term one entry lacks is outside the evidence set, and the
        // stored terms carry the restriction rather than a per-language gap.
        let graded = GradedLanguageId::from_terms(&[
            (
                tag("en"),
                FitTerms {
                    script: Some(2_033),
                    orthography: Some(1_000_000),
                    lexicon: Some(500_000),
                    grammar: None,
                },
            ),
            (
                tag("de"),
                FitTerms {
                    script: Some(2_033),
                    orthography: Some(1_000_000),
                    lexicon: None,
                    grammar: None,
                },
            ),
        ]);
        assert_eq!(graded.fits.len(), 2);
        assert!(graded.fits.iter().all(|fit| fit.terms.lexicon.is_none()));
        // Both are (200_000 * 2_033 + 300_000 * 1_000_000 + 250_000) / 500_000.
        assert_eq!(graded.fits[0].fit_ppm, 600_813);
        assert_eq!(graded.fits[1].fit_ppm, 600_813);
    }

    #[test]
    fn every_worked_example_of_at2_comes_out_of_from_terms() {
        // AT-2: each number is FF-4 applied to the terms of a worked example,
        // with A(W) = 900_000 for a lettered window.
        let fit = |script, orthography, lexicon| {
            GradedLanguageId::from_terms(&[(tag("en"), terms(script, orthography, lexicon))])
                .leader()
                .map(|fit| fit.fit_ppm)
        };
        assert_eq!(fit(2_033, 1_000_000, 333_333), Some(481_933), "German");
        assert_eq!(fit(2_033, 823_529, 0), Some(274_961), "Spanish");
        assert_eq!(fit(2_033, 764_706, 0), Some(255_354), "English");
        assert_eq!(fit(2_033, 1_000_000, 0), Some(333_785), "a Latin tie");
        assert_eq!(
            fit(2_033, 1_000_000, 250_000),
            Some(444_896),
            "one closed-class token of four"
        );
        assert_eq!(
            fit(2_033, 1_000_000, 500_000),
            Some(556_007),
            "two closed-class tokens of four"
        );
        assert_eq!(
            fit(1_000_000, 1_000_000, 0),
            Some(555_556),
            "kana or Hangul"
        );
        assert_eq!(fit(500_000, 1_000_000, 0), Some(444_444), "Han alone");
        assert_eq!(fit(2_033, 0, 0), Some(452), "the one-letter ß window");
    }

    #[test]
    fn the_floor_and_the_margin_both_have_to_hold() {
        let decided = GradedLanguageId::from_terms(&[
            (tag("de"), terms(2_033, 1_000_000, 333_333)),
            (tag("es"), terms(2_033, 823_529, 0)),
        ]);
        assert!(decided.is_decided());
        assert_eq!(decided.decided_language(), Some(&tag("de")));
        assert_eq!(decided.to_string(), "de 481_933ppm (decided)");

        // Below the absolute floor, even with no runner-up, is not a decision.
        let low = GradedLanguageId::from_terms(&[(tag("de"), terms(2_033, 1_000_000, 0))]);
        assert!(!low.is_decided());
        assert_eq!(low.decided_language(), None);
        assert_eq!(low.to_string(), "de 333_785ppm (undecided)");

        // Above the floor but within the margin is not a decision either.
        let close = GradedLanguageId::from_terms(&[
            (tag("en"), terms(2_033, 1_000_000, 650_000)),
            (tag("de"), terms(2_033, 1_000_000, 550_000)),
        ]);
        assert_eq!(close.fits[0].fit_ppm, 622_674);
        assert_eq!(close.fits[1].fit_ppm, 578_230);
        assert!(!close.is_decided());
    }

    #[test]
    fn a_document_scale_rounding_can_zero_a_window_positive_language() {
        // AT-2/FF-5: en scores 452 on the one-letter "ß" window and 0 once the
        // 1_199-letter Cyrillic window is aggregated with it, so the document
        // omits it though the window reports it.
        let window = GradedLanguageId::from_terms(&[(tag("en"), terms(2_033, 0, 0))]);
        assert_eq!(window.fit_ppm(&tag("en")), 452);
        let document = GradedLanguageId::from_terms(&[(tag("en"), terms(2, 0, 0))]);
        assert_eq!(document.fits.len(), 0);
        assert_eq!(document.fit_ppm(&tag("en")), 0);
    }

    #[test]
    fn a_graded_value_round_trips_through_serde() {
        let graded = GradedLanguageId::from_terms(&[
            (tag("de"), terms(2_033, 1_000_000, 333_333)),
            (tag("es"), terms(2_033, 823_529, 0)),
        ]);
        let json = serde_json::to_string(&graded).expect("serialize");
        let decoded: GradedLanguageId = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, graded);
        assert!(json.contains("\"grammar\":null"), "{json}");
    }
}
