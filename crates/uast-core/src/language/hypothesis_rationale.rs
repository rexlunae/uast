//! The evidence that produced a language hypothesis.

use serde::{Deserialize, Serialize};

/// Why a [`LanguageHypothesis`](crate::language::LanguageHypothesis) was
/// offered, so a caller can weight signals differently or reject a default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HypothesisRationale {
    /// The lexicon matched one or more words against this language.
    Lexicon,
    /// Character-frequency and n-gram evidence from a language detector.
    Statistical,
    /// Lexicon and statistical evidence disagree about the language.
    ConflictingEvidence,
    /// No lexicon entry matched, but a disambiguating signal names this
    /// language: a script unique to it, or the absence of kana for Chinese.
    UniqueScript,
    /// The script is shared with other languages, so this candidate is the
    /// catalog's default rather than a finding.
    SharedScript,
}
