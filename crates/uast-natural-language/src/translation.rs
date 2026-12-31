//! Seed-backed sentence translation and language discovery.
//!
//! These are convenience APIs over [`crate::Chunker`], [`crate::Translator`]
//! and [`crate::Realizer`], not a comprehensive machine-translation dictionary.
//! Use [`SentenceAnalysis`] to retain the dependency representation and realize
//! it in several targets without reading the source again.

use std::sync::OnceLock;

use uast_core::LanguageTag;

use crate::closed_class::ClosedClass;
use crate::{Catalog, LanguageProfile, NaturalLanguageParser, SentenceAnalysis};

/// One demonstration phrase table: source tag, target tag, and lemma pairs.
pub type Builtin = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// Demonstration lemma mappings, not a general translation dictionary.
///
/// The English/Spanish/German entries cover the demonstrated clauses, and
/// French covers one copular clause with agreement. Other directions currently
/// supply isolated vocabulary, not complete clauses; missing articles and
/// copulas are not replaced with approximate meanings.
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
        &[
            ("el", "the"),
            ("casa", "house"),
            ("grande", "big"),
            ("ser", "be"),
        ],
    ),
    (
        "en",
        "fr",
        &[
            ("the", "le"),
            ("house", "maison"),
            ("big", "grand"),
            ("be", "être"),
        ],
    ),
    (
        "fr",
        "en",
        &[
            ("le", "the"),
            ("maison", "house"),
            ("grand", "big"),
            ("être", "be"),
        ],
    ),
    (
        "es",
        "fr",
        &[
            ("el", "le"),
            ("casa", "maison"),
            ("grande", "grand"),
            ("ser", "être"),
        ],
    ),
    (
        "fr",
        "es",
        &[
            ("le", "el"),
            ("maison", "casa"),
            ("grand", "grande"),
            ("être", "ser"),
        ],
    ),
    (
        "en",
        "de",
        &[
            ("the", "der"),
            ("house", "Haus"),
            ("big", "groß"),
            ("be", "sein"),
        ],
    ),
    (
        "de",
        "en",
        &[
            ("der", "the"),
            ("Haus", "house"),
            ("groß", "big"),
            ("sein", "be"),
            ("Hund", "dog"),
            ("Mann", "man"),
            ("sehen", "see"),
        ],
    ),
    ("en", "ja", &[("house", "家"), ("big", "大きい")]),
    (
        "ja",
        "en",
        &[
            ("家", "house"),
            ("大きい", "big"),
            ("だ", "be"),
            ("行", "line"),
            ("日", "day"),
            ("一", "one"),
            ("二", "two"),
            ("三", "three"),
            ("四", "four"),
            ("五", "five"),
            ("六", "six"),
            ("七", "seven"),
            ("八", "eight"),
            ("九", "nine"),
            ("十", "ten"),
        ],
    ),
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

/// Detects with the built-in catalog and the profiled seed lexicons.
///
/// Built-in decisions win by default (preserving dialect distinctions such as
/// `en-GB`), unless the full seeded catalog decides a different base language
/// with strictly stronger multi-word lexical evidence (preventing single shared
/// demo words in `Catalog::builtin()` such as `casa` or `猫` from hijacking
/// Portuguese or Chinese sentences). Undecided input remains `None`.
fn lexical_leader(
    analysis: &uast_core::NaturalLanguageAnalysis,
) -> Option<&uast_core::LanguageHypothesis> {
    let best = analysis.best()?;
    let strictly_leads = best.lexicon_matches >= 1
        && (best.is_finding()
            || (best.lexicon_matches >= 2
                && best.rationale == uast_core::HypothesisRationale::ConflictingEvidence))
        && analysis
            .hypotheses
            .iter()
            .skip(1)
            .all(|other| best.lexicon_matches > other.lexicon_matches);
    strictly_leads.then_some(best)
}

pub(crate) fn decided_hypothesis(
    analysis: &uast_core::NaturalLanguageAnalysis,
) -> Option<&uast_core::LanguageHypothesis> {
    if let Some(decided) = analysis.fits.decided_language() {
        let decided_base = decided.as_str().split('-').next().unwrap_or_default();
        let decided_hyp = analysis.hypotheses.iter().find(|hypothesis| {
            hypothesis.tag() == decided
                || hypothesis
                    .tag()
                    .as_str()
                    .split('-')
                    .next()
                    .unwrap_or_default()
                    == decided_base
        });
        // A language lacking v1 closed-class data with strictly stronger
        // multi-word lexicon coverage (>= 2 matches) overrides a
        // closed-class-only graded winner (e.g. Krio "Di dog si di os." vs
        // Italian). Languages with v1 closed-class data (e.g. Spanish
        // loanwords in an English sentence) must not override a graded
        // decision.
        if let Some(leader) = lexical_leader(analysis)
            && leader.lexicon_matches >= 2
            && !ClosedClass::has_language(leader.tag())
            && decided_hyp.is_none_or(|hypothesis| hypothesis.lexicon_matches == 0)
            && leader.tag().as_str().split('-').next().unwrap_or_default() != decided_base
        {
            return Some(leader);
        }
        return decided_hyp;
    }
    lexical_leader(analysis)
}

pub fn detected_language(text: &str) -> Option<LanguageTag> {
    let builtin = NaturalLanguageParser::parse(text);
    let seeded = NaturalLanguageParser::parse_with(detection_catalog(), text);
    if let Some(decided) = builtin.fits.decided_language() {
        let decided_base = decided.as_str().split('-').next().unwrap_or_default();
        let builtin_hyp = builtin.hypotheses.iter().find(|hypothesis| {
            hypothesis.tag() == decided
                || hypothesis
                    .tag()
                    .as_str()
                    .split('-')
                    .next()
                    .unwrap_or_default()
                    == decided_base
        });
        let builtin_lexicon = builtin_hyp.map_or(0, |hypothesis| hypothesis.lexicon_matches);
        let builtin_tag = builtin_hyp
            .map(|hypothesis| hypothesis.tag().clone())
            .unwrap_or_else(|| decided.clone());
        if let Some(sbest) = lexical_leader(&seeded)
            && sbest.tag().as_str().split('-').next().unwrap_or_default() != decided_base
            && sbest.lexicon_matches > builtin_lexicon
            && sbest.lexicon_matches >= 2
        {
            return Some(sbest.tag().clone());
        }
        return Some(builtin_tag);
    }
    decided_hypothesis(&seeded)
        .filter(|best| best.lexicon_matches > 0)
        .map(|best| best.tag().clone())
}

fn detection_catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut catalog = Catalog::builtin().clone();
        for seed in LanguageProfile::languages()
            .iter()
            .filter_map(Catalog::seed_for)
        {
            for language in seed.languages {
                if !catalog
                    .languages
                    .iter()
                    .any(|known| known.code == language.code)
                {
                    catalog.languages.push(language);
                }
            }
            for entry in seed.lexicon {
                if !catalog.lexicon.iter().any(|known| {
                    known.language == entry.language && known.headword == entry.headword
                }) {
                    catalog.lexicon.push(entry);
                }
            }
        }
        catalog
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

/// Whether both languages have built-in profiles and distinct base tags, so
/// shared semantic concepts can cross between them without pairwise tables.
///
/// This advertises pipeline support for the profiled pair, not comprehensive
/// dictionary coverage of either language.
pub fn supports_pair(from: &LanguageTag, into: &LanguageTag) -> bool {
    let source = from.as_str().split('-').next();
    let target = into.as_str().split('-').next();
    source != target
        && LanguageProfile::for_language(from).is_some()
        && LanguageProfile::for_language(into).is_some()
}
