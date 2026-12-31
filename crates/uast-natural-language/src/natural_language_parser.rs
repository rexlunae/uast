use serde::{Deserialize, Serialize};
use uast_core::{
    CharacterOccurrence, Document, HypothesisRationale, LanguageHypothesis, LanguagePath,
    LanguageTag, NaturalLanguageAnalysis, WordOccurrence, WritingSystem,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{Catalog, words};

pub(crate) const DETECTOR_LANGUAGE_CODES: &[&str] = &[
    "eo", "en", "ru", "zh", "es", "pt", "it", "bn", "fr", "de", "uk", "ka", "ar", "hi", "ja", "he",
    "yi", "pl", "am", "jv", "ko", "nb", "da", "sv", "fi", "tr", "nl", "hu", "cs", "el", "bg", "be",
    "mr", "kn", "ro", "sl", "hr", "sr", "mk", "lt", "lv", "et", "ta", "vi", "ur", "th", "gu", "uz",
    "pa", "az", "id", "te", "fa", "ml", "or", "my", "ne", "si", "km", "tk", "ak", "zu", "sn", "af",
    "la", "sk", "ca", "tl", "hy", "cy",
];

/// Parses text down from a language family into a specific language, tagging
/// every word with its lexeme metadata along the way.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NaturalLanguageParser;

impl NaturalLanguageParser {
    /// Parses text using the built-in catalog.
    pub fn parse(source: impl Into<String>) -> NaturalLanguageAnalysis {
        Self::parse_with(Catalog::builtin(), source)
    }

    /// Scores one passage against the built-in catalogue: every language the
    /// catalogue holds, with the fit it earns on script, orthography and
    /// lexicon evidence (FF-1…FF-6).
    ///
    /// The result is the graded answer: the leader, every language that fits
    /// above zero with the terms behind it, and the decision as a floor plus a
    /// margin rather than a relative share.
    pub fn grade(source: impl Into<String>) -> uast_core::GradedLanguageId {
        Self::grade_with(Catalog::builtin(), source)
    }

    /// The same against `catalog`, mirroring [`parse_with`](Self::parse_with).
    pub fn grade_with(catalog: &Catalog, source: impl Into<String>) -> uast_core::GradedLanguageId {
        crate::grading::grade_with(catalog, &source.into())
    }

    /// Parses text using `catalog`: words are segmented, matched against the
    /// lexicon, and the family-to-language-to-dialect path is ranked using
    /// lexicon, script, and, for sufficiently informative unmatched text,
    /// statistical evidence. A word shared by several languages credits each
    /// language once, not just the first catalog entry.
    pub fn parse_with(catalog: &Catalog, source: impl Into<String>) -> NaturalLanguageAnalysis {
        let source = source.into();
        let text = Document::new(source.clone());

        let mut words = Vec::new();
        for word in words::pieces(&source)
            .into_iter()
            .filter(|piece| piece.word_like)
            .map(|piece| piece.text)
        {
            words.push(WordOccurrence {
                word: word.to_string(),
                lexeme: catalog.match_word(word),
                characters: characters_of(word),
            });
        }

        let mut language_votes: Vec<(&LanguageTag, usize, usize)> = Vec::new();

        for (index, occurrence) in words.iter().enumerate() {
            let mut matched_languages = Vec::new();
            for entry in &catalog.lexicon {
                if !matched_languages.contains(&&entry.language)
                    && entry.match_word(&occurrence.word).is_some()
                {
                    matched_languages.push(&entry.language);
                    add_vote(&mut language_votes, &entry.language, index, 1);
                }
            }
        }

        // A language written without spaces between words marks a phrase's
        // role with a particle that is written against the word: 富士山は is
        // the noun and the topic, and no token of it is the lexicon's word.
        // A catalog that records which of its languages are written that way
        // finds the words inside the longer token instead.
        let unspaced: Vec<&LanguageTag> = catalog
            .languages
            .iter()
            .filter(|language| writes_words_together(language))
            .map(|language| &language.code)
            .collect();
        for (index, occurrence) in words.iter().enumerate() {
            if occurrence.lexeme.is_some() {
                continue;
            }
            for tag in &unspaced {
                if let Some(matches) = catalog.words_in(&occurrence.word, tag) {
                    add_vote(&mut language_votes, tag, index, matches);
                }
            }
        }
        // Tibetan script (`bo`, `dz`) writes inter-syllable tsheg (`་`, U+0F0B)
        // between syllables, so word-like piece splitting separates multi-syllable
        // words and drops trailing tsheg. Scan contiguous Tibetan text spans
        // (preserving tsheg, stopping at shad `།`/`༎` or non-Tibetan characters)
        // so Tibetan and Dzongkha distinguish cleanly from lexicon matches.
        let tibetan_tags: Vec<&LanguageTag> = catalog
            .languages
            .iter()
            .filter(|language| {
                language
                    .scripts
                    .iter()
                    .any(|s| s.system == WritingSystem::Tibetan)
            })
            .map(|language| &language.code)
            .collect();
        if !tibetan_tags.is_empty()
            && source
                .chars()
                .any(|c| ('\u{0F00}'..='\u{0FFF}').contains(&c))
        {
            let mut span_start: Option<usize> = None;
            let mut span_index = 0usize;
            for (byte_idx, ch) in source.char_indices() {
                let is_tibt_word_char = ('\u{0F00}'..='\u{0FFF}').contains(&ch)
                    && !matches!(ch, '།' | '༎' | '༏' | '༐' | '༑' | '༔');
                if is_tibt_word_char {
                    if span_start.is_none() {
                        span_start = Some(byte_idx);
                    }
                } else if let Some(start) = span_start.take() {
                    let span = &source[start..byte_idx];
                    for tag in &tibetan_tags {
                        if let Some(matches) = catalog.words_in(span, tag) {
                            add_vote(&mut language_votes, tag, span_index, matches);
                        }
                    }
                    span_index += 1;
                }
            }
            if let Some(start) = span_start {
                let span = &source[start..];
                for tag in &tibetan_tags {
                    if let Some(matches) = catalog.words_in(span, tag) {
                        add_vote(&mut language_votes, tag, span_index, matches);
                    }
                }
            }
        }
        // Myanmar script (`my`, `shn`, `mnw`) is written without mandatory word
        // spaces, and ICU's dictionary segmenter is Burmese-only so it frequently
        // splits Shan and Mon words mid-word across pieces. Scan contiguous
        // Myanmar script spans (excluding Myanmar punctuation `၊`/`။`) so
        // lexicon-guided detection sees whole words across all Myanmar-script
        // languages.
        let myanmar_tags: Vec<&LanguageTag> = catalog
            .languages
            .iter()
            .filter(|language| {
                language
                    .scripts
                    .iter()
                    .any(|s| s.system == WritingSystem::Myanmar)
            })
            .map(|language| &language.code)
            .collect();
        if !myanmar_tags.is_empty()
            && source.chars().any(|c| {
                ('\u{1000}'..='\u{109F}').contains(&c)
                    || ('\u{A9E0}'..='\u{A9FF}').contains(&c)
                    || ('\u{AA60}'..='\u{AA7F}').contains(&c)
            })
        {
            let mut mymr_span_votes: Vec<(&LanguageTag, usize, usize)> = Vec::new();
            let mut span_start: Option<usize> = None;
            let mut span_index = 0usize;
            for (byte_idx, ch) in source.char_indices() {
                let is_mymr_word_char = (('\u{1000}'..='\u{109F}').contains(&ch)
                    || ('\u{A9E0}'..='\u{A9FF}').contains(&ch)
                    || ('\u{AA60}'..='\u{AA7F}').contains(&ch))
                    && !matches!(ch, '၊' | '။');
                if is_mymr_word_char {
                    if span_start.is_none() {
                        span_start = Some(byte_idx);
                    }
                } else if let Some(start) = span_start.take() {
                    let span = &source[start..byte_idx];
                    for tag in &myanmar_tags {
                        if let Some(matches) = catalog.words_in(span, tag) {
                            add_vote(&mut mymr_span_votes, tag, span_index, matches);
                        }
                    }
                    span_index += 1;
                }
            }
            if let Some(start) = span_start {
                let span = &source[start..];
                for tag in &myanmar_tags {
                    if let Some(matches) = catalog.words_in(span, tag) {
                        add_vote(&mut mymr_span_votes, tag, span_index, matches);
                    }
                }
            }
            // Full-span Myanmar segmentation replaces rather than double-counts
            // ICU word votes for the same language.
            for (tag, span_count, idx) in mymr_span_votes {
                let existing = language_votes
                    .iter()
                    .find(|(candidate, _, _)| *candidate == tag)
                    .map_or(0, |(_, count, _)| *count);
                if span_count > existing {
                    add_vote(&mut language_votes, tag, idx, span_count - existing);
                }
            }
        }

        let hypotheses = rank_hypotheses(catalog, &words, &language_votes, &source);
        let path = hypotheses.first().map(|h| h.path.clone());

        if let Some(path) = &path {
            for occurrence in &mut words {
                if let Some(matched) = catalog
                    .lexicon
                    .iter()
                    .filter(|entry| entry.language == path.language.code)
                    .find_map(|entry| entry.match_word(&occurrence.word))
                {
                    occurrence.lexeme = Some(matched);
                }
                // Match characters against the occurrence's own language
                // when the lexicon identified it, and against the resolved
                // path language only for unmatched words.
                let language = occurrence
                    .lexeme
                    .as_ref()
                    .and_then(|lexeme| catalog.language(&lexeme.language))
                    .unwrap_or(&path.language);

                for character in &mut occurrence.characters {
                    let Some(system) = &character.system else {
                        continue;
                    };
                    let Some(script) = language.script(system) else {
                        continue;
                    };

                    character.matched = script.character(&character.character).cloned();
                }
            }
        }

        NaturalLanguageAnalysis {
            text,
            path,
            words,
            hypotheses,
        }
    }
}

/// Every language the text might be written in, best first.
///
/// # Scoring contract
///
/// Language identification cannot be deterministic, so this is a scoring
/// model with stated rules rather than a single heuristic. Review has
/// repeatedly found inputs that broke an *unstated* variant of these rules,
/// so the rules are written down here and every one has a test. Prefer
/// judging a change against these rules to reporting an instance that breaks
/// them silently; if a rule is wrong, change the rule and its test together.
///
/// **R1. Lexicon evidence dominates.** A matched headword belongs to a
/// language. No amount of script evidence may displace a language that the
/// lexicon matched, so script-only candidates are capped strictly below one
/// lexicon match ([`SCRIPT_ONLY_MAX`] < [`LEXICON_WEIGHT`]).
///
/// **R2. Script only orders what the lexicon cannot name.** Script evidence
/// exists to answer "which language is this" when no headword matched, and to
/// break ties between candidates that already have equal lexicon evidence.
/// It never outranks lexicon evidence. A statistical model can distinguish
/// languages sharing a script when no lexicon evidence exists. When it
/// strongly disagrees with all lexicon leaders, the result stays undecided.
///
/// **R3. Ambiguity is computed from observation.** A script is discounted by
/// how many catalog languages claim *that observed script*, never by one the
/// passage does not contain. Japanese claiming Han does not weaken its kana
/// when no Han appears.
///
/// **R4. Absence of evidence is not evidence.** A candidate needs positive
/// support: a lexicon match, or observed characters in a script it claims. A
/// language whose scripts are absent does not appear at all.
///
/// **R5. Ordering is deterministic and total.** Equal scores break by the
/// earliest lexicon occurrence, then by tag. Ranking uses raw weights, not
/// rounded confidence, so rounding can never reorder a result.
///
/// **R6. Ambiguity is reported, not hidden.** Where the top two candidates are
/// close, `is_decided` is false and both are returned with their confidence.
/// The leader is a best guess, not a claim.
fn rank_hypotheses(
    catalog: &Catalog,
    words: &[WordOccurrence],
    language_votes: &[(&LanguageTag, usize, usize)],
    source: &str,
) -> Vec<LanguageHypothesis> {
    let systems = script_counts(words);
    let has_kana = systems
        .iter()
        .any(|(s, _)| matches!(s, WritingSystem::Hiragana | WritingSystem::Katakana));
    let mut candidates: Vec<(LanguageHypothesis, f64)> = Vec::new();

    // Every language with lexicon evidence, scored on that evidence plus the
    // script characters it claims. Script contributes only a bounded bonus:
    // a passage being long does not make a matched headword less true.
    for &(tag, count, first_index) in language_votes {
        let Some(language) = catalog.language(tag) else {
            continue;
        };
        let hypothesis = LanguageHypothesis {
            path: resolved_path(language, words, tag),
            confidence_ppm: 0,
            lexicon_matches: count,
            script_characters: script_for(language, &systems),
            rationale: HypothesisRationale::Lexicon,
        };
        let observed: usize = systems.iter().map(|(_, count)| *count).sum();
        let w = lexicon_weight(&hypothesis, first_index, observed);
        candidates.push((hypothesis, w));
    }

    let lexicon_leaders: Vec<LanguageTag> = candidates
        .iter()
        .filter(|(h, _)| h.lexicon_matches > 0)
        .map(|(h, _)| h.path.language.code.clone())
        .collect();

    // Script fills in every language the lexicon could not name, including
    // languages with no lexicon coverage at all. Candidates the lexicon
    // already selected are skipped, so their counts are not double-counted.
    for language in &catalog.languages {
        if lexicon_leaders.contains(&language.code) {
            continue;
        }
        let characters = script_for(language, &systems);
        if characters == 0 {
            continue;
        }
        let rationale = hypothesis_rationale(catalog, language, &systems, has_kana);
        let Some(rationale) = rationale else {
            continue;
        };
        let hypothesis = LanguageHypothesis {
            path: resolved_path(language, words, &language.code),
            confidence_ppm: 0,
            lexicon_matches: 0,
            script_characters: characters,
            rationale,
        };
        let w = script_weight(&hypothesis, catalog, &systems);
        candidates.push((hypothesis, w));
    }

    statistical_evidence(catalog, words, source, &systems, &mut candidates);
    candidates.retain(|(_, w)| *w > 0.0);
    let total: f64 = candidates.iter().map(|(_, w)| *w).sum();
    if total <= 0.0 {
        return Vec::new();
    }
    // Sort on the raw weights, then round. Ranking by the rounded parts per
    // million would let two near-equal candidates tie and fall back to the
    // language tag, letting alphabetical order decide a near-tie.
    let mut ranked = candidates;
    ranked.sort_by(|(a_h, a_w), (b_h, b_w)| {
        b_w.total_cmp(a_w)
            .then_with(|| a_h.path.language.code.cmp(&b_h.path.language.code))
    });
    let mut remainders = Vec::with_capacity(ranked.len());
    let mut rounded_total = 0_u32;
    for (hypothesis, weight) in &mut ranked {
        let scaled = *weight / total * 1_000_000.0;
        let rounded_down = scaled.floor();
        hypothesis.confidence_ppm = rounded_down as u32;
        rounded_total += hypothesis.confidence_ppm;
        // Quotas that are mathematically tied can differ by a few binary
        // floating-point ulps. Bucket at sub-billionth-of-a-ppm precision so
        // the deterministic raw-rank tie-break does not move a decision
        // margin below its threshold.
        remainders.push(((scaled - rounded_down) * 1_000_000_000.0).round() as u64);
    }
    let correction = 1_000_000_u32.saturating_sub(rounded_total);
    debug_assert!(rounded_total <= 1_000_000);
    let mut remainder_order: Vec<_> = (0..ranked.len()).collect();
    remainder_order.sort_by(|&left, &right| {
        remainders[right]
            .cmp(&remainders[left])
            .then_with(|| left.cmp(&right))
    });
    debug_assert!(correction as usize <= remainder_order.len());
    for index in remainder_order.into_iter().take(correction as usize) {
        ranked[index].0.confidence_ppm += 1;
    }
    ranked.into_iter().map(|(h, _)| h).collect()
}

/// The detector searches its complete model rather than a filtered catalog.
/// Conflicting lexicon and statistical evidence leaves the result undecided.
fn statistical_evidence(
    catalog: &Catalog,
    words: &[WordOccurrence],
    source: &str,
    systems: &[(WritingSystem, usize)],
    candidates: &mut Vec<(LanguageHypothesis, f64)>,
) {
    // A few letters are not a language, whatever the detector says about them.
    // `whatlang` is only consulted once there is a word to consult it about;
    // how much of its answer to believe is the confidence gate below, and that
    // is the gate that decides. A length threshold cannot stand in for it:
    // "The cat is on the mat." is sixteen letters and the detector is 0.81 sure
    // of it, while a longer passage it is 0.005 sure of must not be believed
    // either.
    if source.chars().filter(|c| c.is_alphabetic()).count() < 8 {
        return;
    }
    let Some(info) = whatlang::detect(source) else {
        return;
    };
    // The other scripts are attributed by the detector solely from script,
    // not from an n-gram model. Keep our existing ambiguity handling for them.
    if !matches!(
        info.script(),
        whatlang::Script::Latin
            | whatlang::Script::Cyrillic
            | whatlang::Script::Arabic
            | whatlang::Script::Devanagari
            | whatlang::Script::Hebrew
    ) || info.confidence() < 0.8
    {
        return;
    }
    let system = match info.script() {
        whatlang::Script::Latin => WritingSystem::Latin,
        whatlang::Script::Cyrillic => WritingSystem::Cyrillic,
        whatlang::Script::Arabic => WritingSystem::Arabic,
        whatlang::Script::Devanagari => WritingSystem::Devanagari,
        whatlang::Script::Hebrew => WritingSystem::Hebrew,
        _ => return,
    };
    let total: usize = systems.iter().map(|(_, count)| count).sum();
    let matching = systems
        .iter()
        .find(|(s, _)| *s == system)
        .map_or(0, |(_, n)| *n);
    if matching.saturating_mul(5) < total.saturating_mul(4) {
        return;
    }
    let code = detector_code(info.lang());
    if candidates.iter().any(|(h, _)| h.lexicon_matches > 0) {
        let most_matches = candidates
            .iter()
            .map(|(hypothesis, _)| hypothesis.lexicon_matches)
            .max()
            .unwrap_or(0);
        let agrees = candidates.iter().any(|(hypothesis, _)| {
            hypothesis.lexicon_matches == most_matches
                && hypothesis.path.language.code.as_str().split('-').next() == Some(code)
        });
        if !agrees {
            for (hypothesis, _) in candidates.iter_mut() {
                if hypothesis.lexicon_matches > 0 {
                    hypothesis.rationale = HypothesisRationale::ConflictingEvidence;
                }
            }
        }
        return;
    }
    let Some(language) = catalog
        .languages
        .iter()
        .find(|language| language.code.as_str().split('-').next() == Some(code))
    else {
        // A catalog with only one Latin-language entry does not make Latin
        // unique when the independent detector identifies another language.
        for (hypothesis, _) in candidates.iter_mut() {
            hypothesis.rationale = HypothesisRationale::SharedScript;
        }
        return;
    };
    let Some(index) = candidates
        .iter()
        .position(|(hypothesis, _)| hypothesis.path.language.code == language.code)
    else {
        candidates.push((
            LanguageHypothesis {
                path: resolved_path(language, words, &language.code),
                confidence_ppm: 0,
                lexicon_matches: 0,
                script_characters: script_for(language, systems),
                rationale: HypothesisRationale::Statistical,
            },
            0.0,
        ));
        let index = candidates.len() - 1;
        return apply_statistical_weight(candidates, index, info.confidence());
    };
    candidates[index].0.rationale = HypothesisRationale::Statistical;
    apply_statistical_weight(candidates, index, info.confidence());
}

fn apply_statistical_weight(
    candidates: &mut [(LanguageHypothesis, f64)],
    index: usize,
    confidence: f64,
) {
    let other: f64 = candidates
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, (_, weight))| weight)
        .sum();
    let confidence = confidence.clamp(0.0, 0.99);
    candidates[index].1 =
        (other.max(1.0) * confidence / (1.0 - confidence)).max(candidates[index].1);
}

fn detector_code(language: whatlang::Lang) -> &'static str {
    use whatlang::Lang::*;
    match language {
        Epo => "eo",
        Eng => "en",
        Rus => "ru",
        Cmn => "zh",
        Spa => "es",
        Por => "pt",
        Ita => "it",
        Ben => "bn",
        Fra => "fr",
        Deu => "de",
        Ukr => "uk",
        Kat => "ka",
        Ara => "ar",
        Hin => "hi",
        Jpn => "ja",
        Heb => "he",
        Yid => "yi",
        Pol => "pl",
        Amh => "am",
        Jav => "jv",
        Kor => "ko",
        Nob => "nb",
        Dan => "da",
        Swe => "sv",
        Fin => "fi",
        Tur => "tr",
        Nld => "nl",
        Hun => "hu",
        Ces => "cs",
        Ell => "el",
        Bul => "bg",
        Bel => "be",
        Mar => "mr",
        Kan => "kn",
        Ron => "ro",
        Slv => "sl",
        Hrv => "hr",
        Srp => "sr",
        Mkd => "mk",
        Lit => "lt",
        Lav => "lv",
        Est => "et",
        Tam => "ta",
        Vie => "vi",
        Urd => "ur",
        Tha => "th",
        Guj => "gu",
        Uzb => "uz",
        Pan => "pa",
        Aze => "az",
        Ind => "id",
        Tel => "te",
        Pes => "fa",
        Mal => "ml",
        Ori => "or",
        Mya => "my",
        Nep => "ne",
        Sin => "si",
        Khm => "km",
        Tuk => "tk",
        Aka => "ak",
        Zul => "zu",
        Sna => "sn",
        Afr => "af",
        Lat => "la",
        Slk => "sk",
        Cat => "ca",
        Tgl => "tl",
        Hye => "hy",
        Cym => "cy",
    }
}

/// How the script-only evidence for `language` should be labelled, or `None`
/// when the script cannot be attributed to it.
///
/// A script shared by languages outside the catalog is still not a finding,
/// even if only one catalog entry claims it. Han is written by Chinese and
/// Japanese alike, so kana presence distinguishes Japanese.
fn hypothesis_rationale(
    catalog: &Catalog,
    language: &uast_core::Language,
    systems: &[(WritingSystem, usize)],
    has_kana: bool,
) -> Option<HypothesisRationale> {
    if language.code == "zh".parse::<LanguageTag>().expect("Chinese tag") && has_kana {
        return None;
    }
    if language.code == "ja".parse::<LanguageTag>().expect("Japanese tag")
        && !has_kana
        && catalog
            .language(&"zh".parse::<LanguageTag>().expect("valid language tag"))
            .is_some()
    {
        return None;
    }
    let unique = systems.iter().filter(|(system, _)| {
        language.script(system).is_some()
            && script_claims(catalog, system) == 1
            && !matches!(
                system,
                WritingSystem::Latin
                    | WritingSystem::Cyrillic
                    | WritingSystem::Arabic
                    | WritingSystem::Devanagari
                    | WritingSystem::Hebrew
                    | WritingSystem::Greek
                    | WritingSystem::Georgian
                    | WritingSystem::TaiTham
                    | WritingSystem::Mongolian
                    | WritingSystem::Phoenician
                    | WritingSystem::OldTurkic
                    | WritingSystem::Runic
                    | WritingSystem::Glagolitic
                    | WritingSystem::Ogham
                    | WritingSystem::Cuneiform
                    | WritingSystem::EgyptianHieroglyphs
                    | WritingSystem::InscriptionalParthian
                    | WritingSystem::PhagsPa
                    | WritingSystem::Javanese
                    | WritingSystem::Balinese
                    | WritingSystem::Buginese
                    | WritingSystem::Batak
                    | WritingSystem::Sundanese
                    | WritingSystem::Kaithi
                    | WritingSystem::Modi
                    | WritingSystem::Bopomofo
            )
            && !matches!(
                system,
                WritingSystem::Other(code)
                    if matches!(
                        code.as_str(),
                        "Avst"
                            | "Armi"
                            | "Adlm"
                            | "Osge"
                            | "Mtei"
                            | "Rohg"
                            | "Cakm"
                            | "Mroo"
                            | "Ugar"
                            | "Ital"
                            | "Sarb"
                            | "Sora"
                            | "Bass"
                            | "Sylo"
                            | "Kali"
                            | "Phli"
                            | "Sogd"
                            | "Wara"
                            | "Mend"
                            | "Lyci"
                            | "Brah"
                            | "Khar"
                            | "Saur"
                            | "Dogr"
                            | "Gonm"
                            | "Wcho"
                            | "Tang"
                            | "Buhd"
                            | "Hano"
                            | "Tagb"
                            | "Cari"
                            | "Lydi"
                            | "Hluw"
                            | "Merc"
                            | "Narb"
                            | "Mani"
                            | "Gong"
                            | "Rjng"
                            | "Talu"
                            | "Ahom"
                            | "Chrs"
                            | "Marc"
                            | "Kits"
                            | "Hmng"
                            | "Hmnp"
                            | "Pauc"
                            | "Plrd"
                            | "Ougr"
                            | "Toto"
                            | "Tnsa"
                            | "Aghb"
                            | "Cprt"
                            | "Lina"
                            | "Linb"
                            | "Medf"
                            | "Soyo"
                            | "Nagm"
                            | "Mult"
                            | "Takr"
                            | "Khoj"
                            | "Yezi"
                            | "Newa"
                            | "Vith"
                            | "Nshu"
                            | "Zanb"
                            | "Elym"
                            | "Mahj"
                            | "Perm"
                            | "Hung"
                            | "Sidd"
                            | "Bhks"
                            | "Shrd"
                            | "Tirh"
                            | "Palm"
                            | "Nbat"
                            | "Hatr"
                            | "Sind"
                            | "Cpmn"
                            | "Elba"
                            | "Gran"
                            | "Maka"
                            | "Kawi"
                            | "Phlp"
                            | "Sogo"
                            | "Mero"
                            | "Diak"
                            | "Nand"
                            | "Dsrt"
                            | "Shaw"
                            | "Todr"
                            | "Krai"
                            | "Gukh"
                            | "Sunu"
                            | "Gara"
                            | "Onao"
                            | "Tutg"
                            | "Dupl"
                            | "Tglg"
                    )
            )
    });
    if unique.count() > 0
        || (language.code == "zh".parse::<LanguageTag>().expect("Chinese tag")
            || language.code == "ja".parse::<LanguageTag>().expect("Japanese tag"))
    {
        Some(HypothesisRationale::UniqueScript)
    } else {
        Some(HypothesisRationale::SharedScript)
    }
}

/// How much one lexicon match is worth when a candidate has lexicon evidence.
const LEXICON_WEIGHT: f64 = 100.0;

/// The largest bonus script evidence can add to a lexicon candidate.
///
/// Bounded on purpose. Devin review caught the previous unbounded version
/// letting a long Latin passage outscore a matched Indonesian headword, so
/// ordinary text replaced a recognized language with a script default. A
/// matched headword is real evidence that the passage is in that language;
/// extra length cannot make it less so. The bonus only separates candidates
/// that already have lexicon evidence, so it never overturns one.
const SCRIPT_BONUS_MAX: f64 = 20.0;

/// The unnormalized weight of a candidate that has lexicon evidence.
///
/// Script adds at most [`SCRIPT_BONUS_MAX`], and only in proportion to how
/// much of the passage the language's own scripts cover. `first_index` breaks
/// ties the way the previous parser did: equal vote counts go to the language
/// whose evidence appeared first, so moving a word does not flip the result.
fn lexicon_weight(h: &LanguageHypothesis, first_index: usize, observed: usize) -> f64 {
    let bonus = SCRIPT_BONUS_MAX * script_coverage(h, observed);
    // A sub-unit tiebreak in favour of the earlier occurrence, so ties resolve
    // deterministically without perturbing the main score.
    let order = 1.0 / (1.0 + first_index as f64);
    (h.lexicon_matches as f64) * LEXICON_WEIGHT + bonus + order
}

/// The largest score a script-only candidate can reach.
///
/// Strictly below [`LEXICON_WEIGHT`]: a passage being long does not make a
/// language identifiable without lexicon evidence, and no amount of script
/// should displace the only matched language. Devin review caught
/// `rumah` + 110 Hangul syllables preferring Korean over Indonesian for
/// exactly this reason.
const SCRIPT_ONLY_MAX: f64 = LEXICON_WEIGHT - 1.0;

/// The unnormalized weight of a script-only candidate.
///
/// Each observed writing system is discounted by *its own* claimant count and
/// the discounts are summed, so a script unique to one language counts fully
/// and a script shared by two counts half. Only scripts that actually appear
/// contribute: an unobserved Han inventory must not discount Japanese's kana.
/// Devin review caught both mistakes — applying Latin's discount to every
/// candidate, and halving kana through an unclaimed Han inventory.
fn script_weight(
    h: &LanguageHypothesis,
    catalog: &Catalog,
    systems: &[(WritingSystem, usize)],
) -> f64 {
    let language = &h.path.language;
    let mut score = 0.0;
    for (system, observed) in systems {
        if language.script(system).is_none() {
            continue;
        }
        let claims = script_claims(catalog, system);
        if claims > 0 {
            score += *observed as f64 / claims as f64;
        }
    }
    score.min(SCRIPT_ONLY_MAX)
}

/// The share of the passage's script characters that belong to `h`'s language.
///
/// A real ratio, not a flag. Devin review caught the previous version
/// returning 1.0 for any positive count, so `color كتاب` + Arabic gave English
/// and Arabic the same bonus and the earlier match decided the result even
/// when almost every character was Arabic.
fn script_coverage(h: &LanguageHypothesis, observed: usize) -> f64 {
    if observed == 0 || h.script_characters == 0 {
        return 0.0;
    }
    (h.script_characters as f64 / observed as f64).min(1.0)
}

/// The graphemes of `word` with their writing systems.
///
/// A letter Unicode assigns to no single script, such as the Hawaiian ʻokina
/// (U+02BB, script Common), takes the script of the word it is written in, so
/// "Hawaiʻi" counts as wholly Latin. Digits and symbols stay unscripted.
fn characters_of(word: &str) -> Vec<CharacterOccurrence> {
    let mut characters: Vec<CharacterOccurrence> = word
        .graphemes(true)
        .map(|cluster| CharacterOccurrence {
            character: cluster.to_string(),
            system: WritingSystem::of_grapheme(cluster),
            matched: None,
        })
        .collect();
    let word_script = characters
        .iter()
        .find_map(|character| character.system.clone());
    if let Some(word_script) = word_script {
        for character in &mut characters {
            let is_letter = character
                .character
                .chars()
                .next()
                .is_some_and(char::is_alphabetic);
            if character.system.is_none() && is_letter {
                character.system = Some(word_script.clone());
            }
        }
    }
    characters
}

/// Character counts per writing system across all words.
fn script_counts(words: &[WordOccurrence]) -> Vec<(WritingSystem, usize)> {
    let mut counts: Vec<(WritingSystem, usize)> = Vec::new();
    for occurrence in words {
        for character in &occurrence.characters {
            let Some(system) = &character.system else {
                continue;
            };
            match counts.iter_mut().find(|(seen, _)| seen == system) {
                Some((_, count)) => *count += 1,
                None => counts.push((system.clone(), 1)),
            }
        }
    }
    counts
}

/// Script characters belonging to `language`.
///
/// Every observed writing system the language claims contributes, so Japanese
/// text mixing Han with kana counts both. Devin review caught the previous
/// per-system loop recording only the first system a language matched, which
/// understated Japanese evidence.
fn script_for(language: &uast_core::Language, systems: &[(WritingSystem, usize)]) -> usize {
    systems
        .iter()
        .filter(|(system, _)| language.script(system).is_some())
        .map(|(_, count)| *count)
        .sum()
}

/// How many catalog languages claim `system`.
fn script_claims(catalog: &Catalog, system: &WritingSystem) -> usize {
    catalog
        .languages
        .iter()
        .filter(|language| language.script(system).is_some())
        .count()
}

/// The family-to-language-to-dialect path for `language`.
///
/// Dialect votes count only for occurrences of this language, so a foreign tag
/// cannot erase its dialect.
fn resolved_path(
    language: &uast_core::Language,
    words: &[WordOccurrence],
    tag: &LanguageTag,
) -> LanguagePath {
    let mut dialect_votes: Vec<(&LanguageTag, usize, usize)> = Vec::new();
    for (index, occurrence) in words.iter().enumerate() {
        let Some(lexeme) = &occurrence.lexeme else {
            continue;
        };
        if &lexeme.language != tag {
            continue;
        }
        if let Some(dialect) = &lexeme.dialect {
            add_vote(&mut dialect_votes, dialect, index, 1);
        }
    }
    LanguagePath {
        family: language.family.clone(),
        language: language.clone(),
        dialect: winner(&dialect_votes)
            .and_then(|t| language.dialect(t))
            .cloned(),
    }
}
fn add_vote<'a>(
    votes: &mut Vec<(&'a LanguageTag, usize, usize)>,
    tag: &'a LanguageTag,
    index: usize,
    count: usize,
) {
    match votes.iter_mut().find(|(candidate, _, _)| *candidate == tag) {
        Some(entry) => entry.1 += count,
        None => votes.push((tag, count, index)),
    }
}

/// Whether `language` writes its words together, with no space between one and
/// the next: its scripts include one that is written without word spaces, such
/// as Han, Hiragana or Thai. It is the same fact a profile states as
/// [`Spacing::None`](crate::Spacing), read here from the record a catalog
/// already carries.
fn writes_words_together(language: &uast_core::Language) -> bool {
    language.scripts.iter().any(|script| {
        matches!(
            script.system,
            WritingSystem::Han
                | WritingSystem::Hiragana
                | WritingSystem::Katakana
                | WritingSystem::Thai
                | WritingSystem::Lao
                | WritingSystem::Khmer
                | WritingSystem::Myanmar
                | WritingSystem::Tibetan
                | WritingSystem::Yi
        )
    })
}

/// Picks the most-voted tag, breaking ties by the earliest occurrence.
fn winner<'a>(votes: &[(&'a LanguageTag, usize, usize)]) -> Option<&'a LanguageTag> {
    let mut best: Option<(&'a LanguageTag, usize, usize)> = None;

    for &(tag, count, first) in votes {
        let replace = match best {
            Some((_, best_count, best_first)) => {
                count > best_count || (count == best_count && first < best_first)
            }
            None => true,
        };

        if replace {
            best = Some((tag, count, first));
        }
    }

    best.map(|(tag, _, _)| tag)
}

#[cfg(test)]
mod tests {
    use super::{DETECTOR_LANGUAGE_CODES, NaturalLanguageParser, detector_code};
    use crate::Catalog;
    use uast_core::{
        Character, CharacterCategory, Component, ComponentRole, Dialect, GrammaticalCategory,
        Inflection, Language, LanguageFamily, LanguageTag, Lexeme, Script, ScriptKind, Spelling,
        WritingSystem,
    };

    #[test]
    fn parse_descends_from_family_to_language_and_dialect() {
        let analysis = NaturalLanguageParser::parse("The colour was learnt quickly.");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(path.family, LanguageFamily::IndoEuropean);
        assert_eq!(
            path.language.code,
            "en".parse::<LanguageTag>().expect("valid language tag")
        );
        assert_eq!(path.language.name, "English");

        let dialect = path.dialect.expect("expected a dialect");
        assert_eq!(
            dialect.tag,
            "en-GB".parse::<LanguageTag>().expect("valid language tag")
        );
        assert_eq!(dialect.name, "British English");

        let colour = &analysis.words[1];
        assert_eq!(colour.word, "colour");
        let lexeme = colour.lexeme.as_ref().expect("expected a lexeme match");
        assert_eq!(lexeme.headword, "color");
        assert_eq!(
            lexeme.language,
            "en".parse::<LanguageTag>().expect("valid language tag")
        );
        assert_eq!(
            lexeme.dialect,
            Some("en-GB".parse::<LanguageTag>().expect("valid language tag"))
        );
        assert!(lexeme.features.is_empty());

        let learnt = &analysis.words[3];
        let lexeme = learnt.lexeme.as_ref().expect("expected a lexeme match");
        assert_eq!(lexeme.headword, "learn");
        assert_eq!(lexeme.features, GrammaticalCategory::PastTense.features());
        assert_eq!(
            lexeme.dialect,
            Some("en-GB".parse::<LanguageTag>().expect("valid language tag"))
        );
    }

    #[test]
    fn canonical_spellings_resolve_without_a_dialect() {
        let analysis = NaturalLanguageParser::parse("The color was learned.");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.language.code,
            "en".parse::<LanguageTag>().expect("valid language tag")
        );
        assert_eq!(path.dialect, None);

        let learned = &analysis.words[3];
        let lexeme = learned.lexeme.as_ref().expect("expected a lexeme match");
        assert_eq!(lexeme.headword, "learn");
        assert_eq!(lexeme.features, GrammaticalCategory::PastTense.features());
        assert_eq!(lexeme.dialect, None);
    }

    #[test]
    fn american_participles_resolve_their_dialect() {
        let analysis = NaturalLanguageParser::parse("I have gotten the book.");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.dialect.map(|dialect| dialect.tag),
            Some("en-US".parse::<LanguageTag>().expect("valid language tag"))
        );

        let gotten = &analysis.words[2];
        let lexeme = gotten.lexeme.as_ref().expect("expected a lexeme match");
        assert_eq!(
            lexeme.features,
            GrammaticalCategory::PastParticiple.features()
        );
    }

    #[test]
    fn majority_dialect_wins_over_isolated_occurrences() {
        let analysis = NaturalLanguageParser::parse("color colour colour");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.dialect.map(|dialect| dialect.tag),
            Some("en-GB".parse::<LanguageTag>().expect("valid language tag"))
        );
    }

    #[test]
    fn tied_dialect_votes_favor_the_earliest_occurrence() {
        let analysis = NaturalLanguageParser::parse("gotten learnt");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.dialect.map(|dialect| dialect.tag),
            Some("en-US".parse::<LanguageTag>().expect("valid language tag"))
        );
    }

    #[test]
    fn other_families_resolve_from_the_lexicon() {
        let indonesian = NaturalLanguageParser::parse("rumah itu besar");
        assert_eq!(
            indonesian.path.as_ref().map(|path| &path.family),
            Some(&LanguageFamily::Austronesian)
        );

        let swahili = NaturalLanguageParser::parse("kitabu hiki ni kizuri");
        assert_eq!(
            swahili.path.as_ref().map(|path| &path.family),
            Some(&LanguageFamily::NigerCongo)
        );
        assert_eq!(
            swahili.path.as_ref().map(|path| &path.language.code),
            Some(&"sw".parse::<LanguageTag>().expect("valid language tag"))
        );

        let arabic = NaturalLanguageParser::parse("كتاب جميل");
        assert_eq!(
            arabic.path.as_ref().map(|path| &path.family),
            Some(&LanguageFamily::AfroAsiatic)
        );

        let japanese = NaturalLanguageParser::parse("猫がいる");
        assert_eq!(
            japanese.path.as_ref().map(|path| &path.family),
            Some(&LanguageFamily::Japonic)
        );
        assert!(japanese.words.iter().any(|word| word.word == "猫"));
    }

    #[test]
    fn characters_resolve_to_the_language_script_inventories() {
        let analysis = NaturalLanguageParser::parse("La casa del niño");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.language.code,
            "es".parse::<LanguageTag>().expect("valid language tag")
        );

        let nino = &analysis.words[3];
        assert_eq!(nino.word, "niño");
        let enye = nino
            .characters
            .iter()
            .find(|character| character.character == "ñ")
            .expect("expected the ñ character");
        assert_eq!(enye.system, Some(WritingSystem::Latin));

        let matched = enye.matched.as_ref().expect("expected ñ in the inventory");
        assert_eq!(matched.category, CharacterCategory::Letter);
        assert_eq!(matched.components.len(), 2);
        assert_eq!(matched.components[0].role, ComponentRole::Base);
        assert_eq!(matched.components[1].role, ComponentRole::Diacritic);

        let latin_only = analysis.words[0]
            .characters
            .iter()
            .all(|character| character.system == Some(WritingSystem::Latin));
        assert!(latin_only);
    }

    #[test]
    fn foreign_occurrences_match_their_own_language_inventory() {
        let analysis = NaturalLanguageParser::parse("color año");

        // The English path wins the tie, but the Spanish occurrence still
        // resolves ñ against the Spanish inventory.
        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.language.code,
            "en".parse::<LanguageTag>().expect("valid language tag")
        );

        let anyo = analysis
            .words
            .iter()
            .find(|word| word.word == "año")
            .expect("expected the year word");
        let matched_lexeme = anyo.lexeme.as_ref().expect("expected año in the lexicon");
        assert_eq!(
            matched_lexeme.language,
            "es".parse::<LanguageTag>().expect("valid language tag")
        );

        let enye = anyo
            .characters
            .iter()
            .find(|character| character.character == "ñ")
            .expect("expected the ñ character");
        let matched = enye
            .matched
            .as_ref()
            .expect("expected ñ in the Spanish inventory");
        assert_eq!(matched.components.len(), 2);
    }

    #[test]
    fn decomposed_input_matches_composed_inventories() {
        let analysis = NaturalLanguageParser::parse("La casa del nin\u{0303}o");

        let cluster = analysis.words[3]
            .characters
            .iter()
            .find(|character| character.character == "n\u{0303}")
            .expect("expected the decomposed cluster");
        assert_eq!(cluster.system, Some(WritingSystem::Latin));

        // The built-in Spanish inventory stores the composed form; the
        // decomposed cluster still resolves to it, components included.
        let matched = cluster
            .matched
            .as_ref()
            .expect("expected the composed ñ entry");
        assert_eq!(matched.components.len(), 2);
        assert_eq!(matched.components[0].role, ComponentRole::Base);
        assert_eq!(matched.components[1].role, ComponentRole::Diacritic);
    }

    #[test]
    fn han_characters_carry_sub_character_components() {
        // The dictionary splits 猫がいる as 猫 / がい / る, so the particle is
        // shown in a sentence where it stands alone.
        let analysis = NaturalLanguageParser::parse("猫が好きです");

        let cat = analysis
            .words
            .iter()
            .find(|word| word.word == "猫")
            .expect("expected the cat word");

        let character = cat.characters[0]
            .matched
            .as_ref()
            .expect("expected 猫 in the inventory");
        assert_eq!(character.category, CharacterCategory::Logogram);
        assert_eq!(character.components.len(), 2);
        assert_eq!(character.components[0].role, ComponentRole::Radical);
        assert_eq!(character.components[1].role, ComponentRole::Base);
        assert_eq!(cat.characters[0].system, Some(WritingSystem::Han));

        let hiragana = analysis
            .words
            .iter()
            .find(|word| word.word == "が")
            .expect("expected the ga character");
        assert_eq!(hiragana.characters[0].system, Some(WritingSystem::Hiragana));
        assert!(hiragana.characters[0].matched.is_none());
    }

    #[test]
    fn dialect_votes_filter_to_the_winning_language() {
        let catalog = Catalog {
            languages: vec![
                Language {
                    name: "English".to_string(),
                    code: "en".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::IndoEuropean,
                    lineage: Vec::new(),
                    dialects: vec![Dialect {
                        name: "British English".to_string(),
                        tag: "en-GB".parse::<LanguageTag>().expect("valid language tag"),
                    }],
                    scripts: Vec::new(),
                },
                Language {
                    name: "Spanish".to_string(),
                    code: "es".parse::<LanguageTag>().expect("valid language tag"),
                    family: LanguageFamily::IndoEuropean,
                    lineage: Vec::new(),
                    dialects: vec![Dialect {
                        name: "Mexican Spanish".to_string(),
                        tag: "es-MX".parse::<LanguageTag>().expect("valid language tag"),
                    }],
                    scripts: Vec::new(),
                },
            ],
            lexicon: vec![
                Lexeme {
                    headword: "hello".to_string(),
                    language: "en".parse::<LanguageTag>().expect("valid language tag"),
                    upos: None,
                    spellings: vec![],
                    inflections: vec![],
                    ..Lexeme::default()
                },
                Lexeme {
                    headword: "hi".to_string(),
                    language: "en".parse::<LanguageTag>().expect("valid language tag"),
                    upos: None,
                    spellings: vec![],
                    inflections: vec![],
                    ..Lexeme::default()
                },
                Lexeme {
                    headword: "color".to_string(),
                    language: "en".parse::<LanguageTag>().expect("valid language tag"),
                    upos: None,
                    spellings: vec![Spelling {
                        form: "colour".to_string(),
                        dialect: Some("en-GB".parse::<LanguageTag>().expect("valid language tag")),
                    }],
                    inflections: vec![],
                    ..Lexeme::default()
                },
                Lexeme {
                    headword: "hogar".to_string(),
                    language: "es".parse::<LanguageTag>().expect("valid language tag"),
                    upos: None,
                    spellings: vec![],
                    inflections: vec![Inflection::of(
                        "hogares",
                        GrammaticalCategory::Plural,
                        Some("es-MX".parse::<LanguageTag>().expect("valid language tag")),
                    )],
                    ..Lexeme::default()
                },
            ],
        };

        // Three English occurrences beat two Spanish ones, but the Spanish
        // dialect votes outnumber the English one.
        let analysis =
            NaturalLanguageParser::parse_with(&catalog, "hello hi colour hogares hogares");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.language.code,
            "en".parse::<LanguageTag>().expect("valid language tag")
        );
        assert_eq!(
            path.dialect.map(|dialect| dialect.tag),
            Some("en-GB".parse::<LanguageTag>().expect("valid language tag"))
        );
    }

    #[test]
    fn canonically_equivalent_clusters_classify_and_match() {
        let catalog = Catalog {
            languages: vec![Language {
                name: "English".to_string(),
                code: "en".parse::<LanguageTag>().expect("valid language tag"),
                family: LanguageFamily::IndoEuropean,
                lineage: Vec::new(),
                dialects: Vec::new(),
                scripts: vec![Script {
                    system: WritingSystem::Latin,
                    kind: ScriptKind::Alphabet,
                    characters: vec![Character {
                        text: "K".to_string(),
                        name: Some("kay".to_string()),
                        category: CharacterCategory::Letter,
                        components: Vec::new(),
                    }],
                }],
            }],
            lexicon: vec![Lexeme {
                headword: "kelvin".to_string(),
                language: "en".parse::<LanguageTag>().expect("valid language tag"),
                upos: None,
                spellings: vec![],
                inflections: vec![],
                ..Lexeme::default()
            }],
        };

        let analysis = NaturalLanguageParser::parse_with(&catalog, "kelvin \u{212A}");

        let cluster = analysis.words[1].characters[0].clone();
        assert_eq!(cluster.character, "\u{212A}");
        assert_eq!(cluster.system, Some(WritingSystem::Latin));

        let matched = cluster
            .matched
            .as_ref()
            .expect("expected the canonical K entry");
        assert_eq!(matched.text, "K");
    }

    #[test]
    fn decomposed_clusters_match_decomposed_inventories() {
        let catalog = Catalog {
            languages: vec![Language {
                name: "Spanish".to_string(),
                code: "es".parse::<LanguageTag>().expect("valid language tag"),
                family: LanguageFamily::IndoEuropean,
                lineage: Vec::new(),
                dialects: Vec::new(),
                scripts: vec![Script {
                    system: WritingSystem::Latin,
                    kind: ScriptKind::Alphabet,
                    characters: vec![Character {
                        text: "n\u{0303}".to_string(),
                        name: Some("eñe".to_string()),
                        category: CharacterCategory::Letter,
                        components: vec![
                            Component {
                                text: "n".to_string(),
                                role: ComponentRole::Base,
                            },
                            Component {
                                text: "\u{0303}".to_string(),
                                role: ComponentRole::Diacritic,
                            },
                        ],
                    }],
                }],
            }],
            lexicon: vec![Lexeme {
                headword: "casa".to_string(),
                language: "es".parse::<LanguageTag>().expect("valid language tag"),
                upos: None,
                spellings: vec![],
                inflections: vec![],
                ..Lexeme::default()
            }],
        };

        let analysis = NaturalLanguageParser::parse_with(&catalog, "La casa del n\u{0303}");

        let path = analysis.path.expect("expected a resolved path");
        assert_eq!(
            path.language.code,
            "es".parse::<LanguageTag>().expect("valid language tag")
        );

        let cluster = analysis.words[3]
            .characters
            .iter()
            .find(|character| character.character == "n\u{0303}")
            .expect("expected one decomposed cluster");
        assert_eq!(cluster.system, Some(WritingSystem::Latin));

        let matched = cluster
            .matched
            .as_ref()
            .expect("expected the cluster in the inventory");
        assert_eq!(matched.components.len(), 2);
        assert_eq!(matched.components[0].role, ComponentRole::Base);
        assert_eq!(matched.components[1].role, ComponentRole::Diacritic);
    }

    #[test]
    fn unmatched_text_resolves_from_script_alone() {
        // The words are unmatched and Latin is shared by several candidates,
        // so the best-ranked path remains an uncertain guess.
        let analysis = NaturalLanguageParser::parse("xyzzy plugh");

        assert!(analysis.path.is_some());
        assert!(!analysis.is_decided());
        assert!(analysis.hypotheses.len() > 1);
        assert_eq!(analysis.words.len(), 2);
        assert!(analysis.words.iter().all(|word| word.lexeme.is_none()));
        assert_eq!(analysis.text.source, "xyzzy plugh");
    }

    #[test]
    fn statistical_evidence_identifies_unlisted_words() {
        for (text, expected) in [
            (
                "Общество с ограниченной ответственностью «ИБС Экспертиза»",
                "ru",
            ),
            (
                "Los viajeros recorrieron las montañas durante varios días y descansaron junto al río.",
                "es",
            ),
            (
                "The travelers crossed the mountains and rested beside the river before continuing.",
                "en",
            ),
            (
                "Die Reisenden überquerten die Berge und ruhten sich am Fluss aus, bevor sie weiterzogen.",
                "de",
            ),
            (
                "Os viajantes atravessaram as montanhas e descansaram perto do rio antes de continuarem a viagem.",
                "pt",
            ),
            (
                "Polscy podróżnicy wędrowali przez góry i odpoczywali nad rzeką, zanim ruszyli dalej.",
                "pl",
            ),
            (
                "Українські мандрівники пройшли через гори й відпочили біля річки, перш ніж продовжити шлях.",
                "uk",
            ),
            (
                "Пътешествениците прекосиха планините и си починаха край реката, преди да продължат пътуването си.",
                "bg",
            ),
            (
                "Ђаци су у школи читали књиге, решавали задатке и разговарали о важним питањима са наставницима.",
                "sr",
            ),
            (
                "Патниците поминаа низ планините и се одморија покрај реката пред да го продолжат патувањето.",
                "mk",
            ),
            (
                "Падарожнікі перайшлі праз горы і адпачылі каля ракі, перш чым працягнуць шлях.",
                "be",
            ),
            (
                "यात्रियों ने पहाड़ पार किए और आगे बढ़ने से पहले नदी के किनारे आराम किया।",
                "hi",
            ),
            (
                "مسافران از میان کوه‌ها گذشتند و پیش از ادامهٔ مسیر کنار رودخانه استراحت کردند.",
                "fa",
            ),
            (
                "مسافروں نے پہاڑوں کو عبور کیا اور سفر جاری رکھنے سے پہلے دریا کے کنارے آرام کیا۔",
                "ur",
            ),
            (
                "המטיילים חצו את ההרים ונחו ליד הנהר לפני שהמשיכו במסע.",
                "he",
            ),
        ] {
            let analysis = NaturalLanguageParser::parse(text);
            assert!(
                analysis.is_decided(),
                "{text:?}: {:?}; detector: {:?}",
                analysis.hypotheses,
                whatlang::detect(text)
            );
            assert_eq!(analysis.best().unwrap().tag().as_str(), expected, "{text}");
            assert_eq!(
                analysis.best().unwrap().rationale,
                uast_core::HypothesisRationale::Statistical
            );
        }
    }

    #[test]
    fn unique_scripts_identify_languages_without_realization_profiles() {
        for (text, expected) in [
            ("ተጓዦቹ ተራሮችን አቋርጠው ጉዞውን ከመቀጠላቸው በፊት በወንዙ አጠገብ አረፉ።", "am"),
            (
                "ভ্রমণকারীরা পাহাড় পেরিয়ে নদীর পাশে বিশ্রাম নিল, তারপর তারা যাত্রা চালিয়ে গেল।",
                "bn",
            ),
            (
                "ಪ್ರಯಾಣಿಕರು ಪರ್ವತಗಳನ್ನು ದಾಟಿ, ಮುಂದುವರಿಯುವ ಮೊದಲು ನದಿಯ ದಡದಲ್ಲಿ ವಿಶ್ರಾಂತಿ ಪಡೆದರು.",
                "kn",
            ),
            (
                "பயணிகள் மலைகளை கடந்து, தொடர்ந்து செல்லும் முன் ஆற்றங்கரையில் ஓய்வெடுத்தனர்.",
                "ta",
            ),
            ("Ճանապարհորդները լեռները անցան և գետի մոտ հանգստացան։", "hy"),
        ] {
            let analysis = NaturalLanguageParser::parse(text);
            assert!(analysis.is_decided(), "{text:?}: {:?}", analysis.hypotheses);
            assert_eq!(analysis.best().unwrap().tag().as_str(), expected, "{text}");
            assert_eq!(
                analysis.best().unwrap().rationale,
                uast_core::HypothesisRationale::UniqueScript
            );
        }
    }

    #[test]
    fn shared_scripts_do_not_decide_a_language_with_one_catalog_claimant() {
        for (text, code) in [("ἄνδρα μοι ἔννεπε", "el"), ("მარგალური ნინა", "ka")]
        {
            let mut catalog = Catalog::builtin().clone();
            catalog
                .languages
                .retain(|language| language.code.as_str() == code);
            catalog.lexicon.clear();
            let analysis = NaturalLanguageParser::parse_with(&catalog, text);
            assert!(
                !analysis.is_decided(),
                "{text:?}: {:?}",
                analysis.hypotheses
            );
            assert!(
                analysis
                    .hypotheses
                    .iter()
                    .all(|hypothesis| !hypothesis.is_finding()),
                "{text:?}: {:?}",
                analysis.hypotheses
            );
        }
    }

    #[test]
    fn confidence_rounding_is_exact_and_preserves_rank_order() {
        let analysis = NaturalLanguageParser::parse("το აქ 안녕");
        let confidences: Vec<_> = analysis
            .hypotheses
            .iter()
            .map(|hypothesis| hypothesis.confidence_ppm)
            .collect();
        assert_eq!(confidences.len(), 3, "{:?}", analysis.hypotheses);
        assert!(
            confidences.windows(2).all(|pair| pair[0] >= pair[1]),
            "{:?}",
            analysis.hypotheses
        );
        assert_eq!(confidences.iter().sum::<u32>(), 1_000_000);
        assert_eq!(
            analysis.best().unwrap().confidence_ppm,
            confidences[0],
            "{:?}",
            analysis.hypotheses
        );
    }

    #[test]
    fn statistical_evidence_does_not_force_a_language_missing_from_the_catalog() {
        let text =
            "Polscy podróżnicy wędrowali przez góry i odpoczywali nad rzeką, zanim ruszyli dalej.";
        assert_eq!(
            whatlang::detect(text).map(|info| detector_code(info.lang())),
            Some("pl")
        );
        let analysis = NaturalLanguageParser::parse(text);
        assert_eq!(analysis.best().unwrap().tag().as_str(), "pl");
        assert_eq!(
            analysis.best().unwrap().rationale,
            uast_core::HypothesisRationale::Statistical
        );
        let mut catalog = Catalog::builtin().clone();
        catalog
            .languages
            .retain(|language| language.code.as_str() == "en");
        catalog.lexicon.clear();
        let restricted = NaturalLanguageParser::parse_with(&catalog, text);
        assert!(!restricted.is_decided(), "{:?}", restricted.hypotheses);
    }

    #[test]
    fn every_statistical_detector_language_is_in_the_builtin_catalog() {
        let catalog = Catalog::builtin();
        for code in DETECTOR_LANGUAGE_CODES {
            let tag = code
                .parse::<LanguageTag>()
                .expect("a detector language tag");
            assert!(catalog.language(&tag).is_some(), "{code}");
        }
    }

    #[test]
    fn statistical_evidence_preserves_uncertainty_for_uninformative_text() {
        for text in [
            "Hello world.",
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            "qzxqzxqzxqzxqzxqzxqzxqzxqzxqzxqzxqzxqzx",
        ] {
            let analysis = NaturalLanguageParser::parse(text);
            assert!(!analysis.is_decided(), "{text}: {:?}", analysis.hypotheses);
        }
    }

    #[test]
    fn a_catalog_with_one_cyrillic_or_latin_language_does_not_make_script_unique() {
        let mut catalog = Catalog::builtin().clone();
        catalog
            .languages
            .retain(|language| language.code.as_str() == "ru");
        catalog.lexicon.clear();
        let short = NaturalLanguageParser::parse_with(&catalog, "Привет");
        assert_eq!(short.best().unwrap().tag().as_str(), "ru");
        assert!(!short.is_decided(), "{:?}", short.hypotheses);

        let mut catalog = Catalog::builtin().clone();
        catalog
            .languages
            .retain(|language| language.code.as_str() == "en");
        catalog.lexicon.clear();
        let short = NaturalLanguageParser::parse_with(&catalog, "Hello");
        assert!(!short.is_decided(), "{:?}", short.hypotheses);
    }

    #[test]
    fn contradictory_lexicon_and_statistical_evidence_is_not_a_finding() {
        let text = "color Los viajeros recorrieron las montañas durante varios días y descansaron junto al río.";
        let analysis = NaturalLanguageParser::parse(text);
        assert_eq!(analysis.best().unwrap().tag().as_str(), "en");
        assert_eq!(
            analysis.best().unwrap().rationale,
            uast_core::HypothesisRationale::ConflictingEvidence
        );
        assert!(!analysis.is_decided());
    }

    #[test]
    fn r6_shared_script_without_lexicon_evidence_is_reported_as_undecided() {
        // "Hello world." matches no lexeme, and Latin is written by English
        // and Spanish alike. The parser must not present a winner as fact.
        let analysis = NaturalLanguageParser::parse("Hello world.");
        assert!(!analysis.is_decided(), "ambiguous text is not decided");
        assert!(analysis.hypotheses.len() >= 2);
        let leaders: Vec<_> = analysis
            .hypotheses
            .iter()
            .take(2)
            .map(|h| h.confidence_ppm)
            .collect();
        // Largest-remainder normalization to 1_000_000 ppm over N equal
        // candidates yields floor(1e6 / N) or floor(1e6 / N) + 1 (when
        // 1_000_000 % N == 1, only the first candidate receives the +1 ppm).
        assert!(
            leaders[0].abs_diff(leaders[1]) <= 1,
            "the two leaders tie within 1 ppm rounding: {leaders:?}"
        );
        assert!(
            analysis.hypotheses.iter().all(|h| !h.is_finding()),
            "no hypothesis claims to be a finding"
        );
    }

    #[test]
    fn r1_script_only_evidence_cannot_displace_a_lexicon_match() {
        // Devin review: script-only weight grew without limit, so `rumah` plus
        // 110 Hangul syllables preferred Korean over the only matched
        // language.
        let source = format!("rumah {}", "한".repeat(110));
        let analysis = NaturalLanguageParser::parse(&source);
        let best = analysis.best().expect("a hypothesis");
        assert_eq!(
            best.tag().as_str(),
            "id",
            "the matched language still leads"
        );
        assert!(best.is_finding());
    }

    #[test]
    fn r3_an_unobserved_script_does_not_discount_an_observed_one() {
        // Devin review: Japanese's kana was halved because Japanese also
        // claims Han, even with no Han in the passage, so one Arabic
        // character tied two kana characters.
        let analysis = NaturalLanguageParser::parse("ああ ب");
        let best = analysis.best().expect("a hypothesis");
        assert_eq!(
            best.tag().as_str(),
            "ja",
            "two kana outweigh one Arabic letter"
        );
        assert!(best.confidence_ppm > 500_000, "{}", best.confidence_ppm);
    }

    #[test]
    fn r2_a_dominant_script_breaks_a_lexicon_tie() {
        // Devin review: script_coverage returned 1.0 for any positive count,
        // so both matched languages got the same bonus and the earlier match
        // won even when almost every character was Arabic.
        let source = format!("color {} كتاب", "ك".repeat(100));
        let analysis = NaturalLanguageParser::parse(&source);
        let best = analysis.best().expect("a hypothesis");
        assert_eq!(best.tag().as_str(), "ar", "Arabic dominates the passage");
    }

    #[test]
    fn r1_long_unmatched_text_cannot_outweigh_a_lexicon_match() {
        // Devin review: an unbounded script score let 150 Latin letters
        // outscore a matched Indonesian headword, so ordinary text replaced a
        // recognized language with a script default.
        let source = format!("rumah {}", "a".repeat(150));
        let analysis = NaturalLanguageParser::parse(&source);
        let best = analysis.best().expect("a hypothesis");
        assert_eq!(
            best.tag().as_str(),
            "id",
            "the matched headword still leads"
        );
        assert!(best.is_finding(), "lexicon evidence is a finding");
    }

    #[test]
    fn japanese_counts_every_script_it_claims() {
        // Devin review: the per-system loop recorded only the first script a
        // language matched, so Han and kana were never summed.
        let analysis = NaturalLanguageParser::parse("日本語のテキスト");
        let best = analysis.best().expect("a hypothesis");
        assert_eq!(best.tag().as_str(), "ja");
        assert_eq!(
            best.script_characters, 8,
            "all eight characters are Japanese script"
        );
    }

    #[test]
    fn r3_a_unique_script_is_not_discounted_by_a_shared_one() {
        // Devin review: the discount was computed from Latin for every
        // candidate, so Hangul was halved and Korean lost to English.
        let analysis = NaturalLanguageParser::parse("안녕 abc");
        let best = analysis.best().expect("a hypothesis");
        assert_eq!(
            best.tag().as_str(),
            "ko",
            "Hangul is Korean's only claimant"
        );
        assert!(best.confidence_ppm > 300_000, "{}", best.confidence_ppm);
    }

    #[test]
    fn r5_equal_lexicon_votes_keep_the_first_occurrence() {
        // The previous parser broke ties by first occurrence; that must not
        // change when the weighting is reworked.
        let analysis = NaturalLanguageParser::parse("casa color");
        let best = analysis.best().expect("a hypothesis");
        assert_eq!(best.tag().as_str(), "es", "Spanish appears first");
        assert!(!analysis.is_decided(), "one vote each is not a decision");
    }

    #[test]
    fn r2_lexicon_evidence_beats_a_shared_script_default() {
        // Indonesian is a Latin script, as are English and Spanish, so script
        // alone cannot decide. The lexicon match must, and be a finding.
        let analysis = NaturalLanguageParser::parse("rumah itu besar");
        assert!(analysis.is_decided(), "lexicon resolves the language");
        let best = analysis.best().expect("a hypothesis");
        assert_eq!(best.tag().as_str(), "id");
        assert!(best.is_finding());
        assert!(best.lexicon_matches > 0);
        assert!(
            analysis
                .hypotheses
                .iter()
                .filter(|h| h.tag().as_str() != "id")
                .all(|h| !h.is_finding()),
            "rivals are script defaults, not findings"
        );
    }

    #[test]
    fn r6_confidences_are_normalized_across_hypotheses() {
        for source in ["Hello world.", "这是一个测试。", "rumah itu besar"] {
            let analysis = NaturalLanguageParser::parse(source);
            let total: u32 = analysis.hypotheses.iter().map(|h| h.confidence_ppm).sum();
            assert!(
                total == 1_000_000,
                "{source:?} confidences sum to {total} ppm"
            );
        }
    }

    #[test]
    fn r4_unique_script_decides_without_lexicon_evidence() {
        for (source, tag) in [("这是一个测试。", "zh"), ("안녕하세요.", "ko")] {
            let analysis = NaturalLanguageParser::parse(source);
            assert!(analysis.is_decided(), "{source:?} is decided");
            let best = analysis.best().expect("a hypothesis");
            assert_eq!(best.tag().as_str(), tag);
            assert_eq!(best.confidence_ppm, 1_000_000, "{source:?} is unambiguous");
        }
    }

    #[test]
    fn empty_text_offers_no_hypothesis() {
        let analysis = NaturalLanguageParser::parse("");
        assert!(analysis.hypotheses.is_empty());
        assert!(!analysis.is_decided());
    }

    #[test]
    fn script_identifies_chinese_japanese_and_korean() {
        for (source, tag) in [
            ("这是一个测试。", "zh"),
            ("日本語のテキスト。", "ja"),
            ("안녕하세요.", "ko"),
        ] {
            let analysis = NaturalLanguageParser::parse(source);
            let path = analysis
                .path
                .unwrap_or_else(|| panic!("{source:?} resolves a language"));
            assert_eq!(
                path.language.code,
                tag.parse::<LanguageTag>()
                    .expect("valid catalog language tag"),
                "{source:?}"
            );
        }
    }

    #[test]
    fn han_without_kana_is_chinese_and_with_kana_is_japanese() {
        // Han is written by both languages, so kana presence is the tiebreak.
        // A Chinese sentence cannot contain kana; a Japanese one almost always
        // mixes it with its kanji.
        let chinese = NaturalLanguageParser::parse("我需要一本书。");
        assert_eq!(
            chinese.path.expect("resolves").language.code,
            "zh".parse::<LanguageTag>().expect("valid language tag")
        );
        let japanese = NaturalLanguageParser::parse("私は本が好きです。");
        assert_eq!(
            japanese.path.expect("resolves").language.code,
            "ja".parse::<LanguageTag>().expect("valid language tag")
        );
    }

    #[test]
    fn empty_text_parses_to_an_empty_analysis() {
        let analysis = NaturalLanguageParser::parse("");

        assert!(analysis.words.is_empty());
        assert!(analysis.path.is_none());
        assert_eq!(analysis.text.source, "");
    }

    #[test]
    fn unscripted_letters_take_the_script_of_their_word() {
        let characters = super::characters_of("Hawaiʻi");
        assert!(
            characters
                .iter()
                .all(|character| character.system == Some(WritingSystem::Latin))
        );

        let characters = super::characters_of("7am");
        assert_eq!(characters[0].system, None);
        assert_eq!(characters[1].system, Some(WritingSystem::Latin));
    }

    #[test]
    fn grade_scores_one_passage_against_the_catalogue() {
        let graded = NaturalLanguageParser::grade("Über mögliche Größe.");
        assert!(graded.is_decided());
        assert_eq!(
            graded.decided_language(),
            Some(&"de".parse::<LanguageTag>().expect("a language tag"))
        );
        // The same passage against a catalogue without German cannot name it.
        let mut catalog = Catalog::builtin().clone();
        catalog
            .languages
            .retain(|language| language.code.as_str() != "de");
        let without_german = NaturalLanguageParser::grade_with(&catalog, "Über mögliche Größe.");
        assert_ne!(
            without_german.decided_language(),
            Some(&"de".parse::<LanguageTag>().expect("a language tag"))
        );
        assert!(without_german.fit_ppm(&"de".parse::<LanguageTag>().expect("a language tag")) == 0);
    }
}
