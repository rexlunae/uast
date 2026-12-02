//! Seed-backed sentence translation and language discovery.
//!
//! These are convenience APIs over [`crate::Chunker`], [`crate::Translator`]
//! and [`crate::Realizer`], not a comprehensive machine-translation dictionary.
//! Use [`SentenceAnalysis`] to retain the dependency representation and realize
//! it in several targets without reading the source again.

use std::sync::OnceLock;

use uast_core::LanguageTag;

use crate::{Catalog, LanguageProfile, NaturalLanguageParser, SentenceAnalysis};

/// One demonstration phrase table: source tag, target tag, and lemma pairs.
pub type Builtin = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// Demonstration lemma mappings, not a general translation dictionary.
pub const BUILTIN_PHRASES: &[Builtin] = &[
    (
        "en",
        "es",
        &[
            ("the", "el"),
            ("house", "casa"),
            ("big", "grande"),
            ("be", "ser"),
        ],
    ),
    (
        "es",
        "en",
        &[("casa", "house"), ("grande", "big"), ("ser", "be")],
    ),
    (
        "en",
        "de",
        &[("house", "Haus"), ("big", "groß"), ("be", "sein")],
    ),
    ("de", "en", &[("Haus", "house"), ("groß", "big")]),
    ("en", "ja", &[("house", "家"), ("big", "大きい")]),
    ("ja", "en", &[("家", "house"), ("大きい", "big")]),
    ("en", "zh", &[("house", "房子"), ("big", "大")]),
    ("zh", "en", &[("房子", "house"), ("大", "big")]),
    ("en", "ko", &[("house", "집"), ("big", "크다")]),
    ("ko", "en", &[("집", "house"), ("크다", "big")]),
    ("en", "id", &[("house", "rumah"), ("big", "besar")]),
    ("id", "en", &[("rumah", "house"), ("besar", "big")]),
    ("en", "sw", &[("house", "nyumba"), ("big", "kubwa")]),
    ("sw", "en", &[("nyumba", "house"), ("kubwa", "big")]),
    ("en", "ar", &[("house", "بيت"), ("big", "كبير")]),
    ("ar", "en", &[("بيت", "house"), ("كبير", "big")]),
];

/// Detects with the built-in catalog first, then the profiled seed lexicons.
///
/// A decided built-in result always wins. Undecided input remains `None`
/// when no seed provides a decision; shared script alone is not a new guess.
pub fn detected_language(text: &str) -> Option<LanguageTag> {
    let analysis = NaturalLanguageParser::parse(text);
    if analysis.is_decided() {
        return analysis.best().map(|best| best.tag().clone());
    }
    for catalog in detection_catalogs() {
        let analysis = NaturalLanguageParser::parse_with(catalog, text);
        if analysis.is_decided() {
            return analysis.best().map(|best| best.tag().clone());
        }
    }
    None
}

fn detection_catalogs() -> &'static [Catalog] {
    static CATALOGS: OnceLock<Vec<Catalog>> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        LanguageProfile::languages()
            .iter()
            .filter_map(Catalog::seed_for)
            .collect()
    })
}

/// Reads, transfers and realizes one sentence using seed catalogs.
///
/// `words` contains source and target **lemmas**, not surface-token replacements.
/// `None` means the sentence could not be analyzed or realized in full. Call
/// [`SentenceAnalysis::read`] and [`SentenceAnalysis::realize`] directly to
/// inspect the dependency representation or the reason for refusal.
pub fn translate_sentence(
    text: &str,
    from: &LanguageTag,
    into: &LanguageTag,
    words: &[(String, String)],
) -> Option<String> {
    SentenceAnalysis::read(text, from)
        .ok()?
        .realize(from, into, words)
        .ok()
}

/// Whether the seed data includes a Russian company-form direction.
///
/// This advertises the supported construction, not arbitrary Russian prose.
pub fn supports_pair(from: &LanguageTag, into: &LanguageTag) -> bool {
    from.as_str().split('-').next() == Some("ru")
        && from != into
        && LanguageProfile::for_language(into).is_some()
}
