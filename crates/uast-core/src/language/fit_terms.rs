use serde::{Deserialize, Serialize};
use std::fmt;

/// The four term values of a [`LanguageFit`](super::LanguageFit), each in
/// parts per million of the term's own best possible score.
///
/// `None` is missing evidence: the scored passage had nothing for that term to
/// look at (FF-3). `Some(0)` is the opposite statement, evidence that every
/// observation contradicted the language. The two are never collapsed and no
/// term is defaulted to fill in a missing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct FitTerms {
    /// Share of the passage's letters written in a script the language claims,
    /// discounted by how many catalogue languages claim each script.
    pub script: Option<u32>,
    /// Share of the passage's letters the language's alphabet writes.
    pub orthography: Option<u32>,
    /// Closed-class share of the passage's lettered word tokens, plus a quarter
    /// of its content-word share, discounted by competing claimants.
    pub lexicon: Option<u32>,
    /// Share of the tagged clauses the language's profile permits (FF-8).
    pub grammar: Option<u32>,
}

impl FitTerms {
    /// Whether the passage carried evidence for no term at all.
    pub fn is_empty(&self) -> bool {
        self.script.is_none()
            && self.orthography.is_none()
            && self.lexicon.is_none()
            && self.grammar.is_none()
    }
}

impl fmt::Display for FitTerms {
    /// `[script 2_033, orthography 1_000_000, lexicon 421_429, grammar —]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let term = |value: Option<u32>| match value {
            Some(ppm) => grouped_ppm(ppm),
            None => "—".to_string(),
        };
        write!(
            f,
            "[script {}, orthography {}, lexicon {}, grammar {}]",
            term(self.script),
            term(self.orthography),
            term(self.lexicon),
            term(self.grammar)
        )
    }
}

/// `value` written with `_` between thousands, the way parts per million read.
pub(crate) fn grouped_ppm(value: u32) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::{FitTerms, grouped_ppm};

    #[test]
    fn missing_evidence_is_distinct_from_zero_evidence() {
        let missing = FitTerms::default();
        assert!(missing.is_empty());
        let zero = FitTerms {
            script: Some(0),
            ..FitTerms::default()
        };
        assert!(!zero.is_empty());
        assert_eq!(zero.script, Some(0));
        assert_eq!(zero.orthography, None);
    }

    #[test]
    fn display_names_each_term_and_dashes_the_missing_ones() {
        let terms = FitTerms {
            script: Some(2_033),
            orthography: Some(1_000_000),
            lexicon: Some(421_429),
            grammar: None,
        };
        assert_eq!(
            terms.to_string(),
            "[script 2_033, orthography 1_000_000, lexicon 421_429, grammar —]"
        );
    }

    #[test]
    fn ppm_values_group_by_thousands() {
        assert_eq!(grouped_ppm(0), "0");
        assert_eq!(grouped_ppm(452), "452");
        assert_eq!(grouped_ppm(2_033), "2_033");
        assert_eq!(grouped_ppm(521_087), "521_087");
        assert_eq!(grouped_ppm(1_000_000), "1_000_000");
    }
}
