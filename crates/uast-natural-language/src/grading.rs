//! The graded language score (FF-1…FF-6) for one scored passage.
//!
//! The passage is scored against every language the catalogue holds, on the
//! four terms of §3.1: script, orthography, lexicon and (from step 4) grammar.
//! Each term is its own evidence in parts per million, computed here with one
//! rounding per term; the combination, the normalization by the evidence that
//! exists, the ordering and the decision are `uast-core`'s
//! `GradedLanguageId::from_terms`, which owns the weights and the formula.
//!
//! A v1 score has no grammar term: `phi_gram` needs a language-independent
//! tagger (FF-8), so the term is always absent and `A(W)` is `900_000` for a
//! lettered window.

use uast_core::{FitTerms, GradedLanguageId, Language, LanguageTag, WritingSystem};

use crate::closed_class::ClosedClass;
use crate::letter_profile::LetterProfile;
use crate::{Catalog, words};

/// The score of `source` against `catalog`.
pub(crate) fn grade_with(catalog: &Catalog, source: &str) -> GradedLanguageId {
    let tokens: Vec<&str> = words::pieces(source)
        .into_iter()
        .filter(|piece| piece.word_like)
        .map(|piece| piece.text)
        .collect();
    let lettered: Vec<&str> = tokens
        .iter()
        .copied()
        .filter(|token| token.chars().any(char::is_alphabetic))
        .collect();
    let letters: Vec<char> = source.chars().filter(|c| c.is_alphabetic()).collect();
    let scripted: Vec<WritingSystem> = letters
        .iter()
        .filter_map(|letter| WritingSystem::of(*letter))
        .collect();
    let script_evidence = !scripted.is_empty();
    let orthography_evidence = !letters.is_empty();
    let lexicon_evidence = !lettered.is_empty();
    if !script_evidence && !orthography_evidence && !lexicon_evidence {
        return GradedLanguageId::from_terms(&[]);
    }
    // How many catalogue languages claim each observed script: the discount
    // `phi_script` applies (FF-2), a property of the catalogue and never a
    // constant.
    let mut claims: Vec<(WritingSystem, usize)> = Vec::new();
    for system in &scripted {
        if !claims.iter().any(|(seen, _)| seen == system) {
            let count = catalog
                .languages
                .iter()
                .filter(|language| language.script(system).is_some())
                .count();
            claims.push((system.clone(), count));
        }
    }
    // Each lettered token's claimants: the closed classes that list it and the
    // language lexicons that hold it. A word shared by two languages is
    // credited half to each rather than to whichever was listed first.
    let folded: Vec<String> = lettered.iter().map(|token| token.to_lowercase()).collect();
    let content_claimants: Vec<usize> = lettered
        .iter()
        .map(|token| {
            catalog
                .languages
                .iter()
                .filter(|language| lexicon_holds(catalog, language, token))
                .count()
        })
        .collect();
    let closed_claimants: Vec<usize> = folded
        .iter()
        .map(|word| ClosedClass::claimants(catalog, word))
        .collect();

    let terms: Vec<(LanguageTag, FitTerms)> = catalog
        .languages
        .iter()
        .map(|language| {
            let script = script_evidence.then(|| {
                let total: u64 = letters
                    .iter()
                    .filter_map(|letter| WritingSystem::of(*letter))
                    .filter(|system| language.script(system).is_some())
                    .map(|system| {
                        claims
                            .iter()
                            .find(|(seen, _)| *seen == system)
                            .map_or(0, |(_, count)| *count as u64)
                    })
                    .filter(|count| *count > 0)
                    .map(|count| half_up(1_000_000, count))
                    .sum();
                half_up(total, letters.len() as u64) as u32
            });
            let orthography = orthography_evidence.then(|| {
                let written = letters
                    .iter()
                    .filter(|letter| LetterProfile::writes(language, **letter))
                    .count() as u64;
                half_up(written * 1_000_000, letters.len() as u64) as u32
            });
            let lexicon = lexicon_evidence.then(|| {
                let mut closed = 0u64;
                let mut content = 0u64;
                for (index, token) in lettered.iter().enumerate() {
                    let closed_count = closed_claimants[index];
                    if closed_count > 0 && ClosedClass::holds(&language.code, &folded[index]) {
                        closed += half_up(1_000_000, closed_count as u64);
                    }
                    let content_count = content_claimants[index];
                    if content_count > 0 && lexicon_holds(catalog, language, token) {
                        content += half_up(1_000_000, content_count as u64);
                    }
                }
                let token_count = lettered.len() as u64;
                let closed_ppm = half_up(closed, token_count);
                let content_ppm = half_up(content, token_count);
                (closed_ppm + content_ppm / 4).min(1_000_000) as u32
            });
            (
                language.code.clone(),
                FitTerms {
                    script,
                    orthography,
                    lexicon,
                    grammar: None,
                },
            )
        })
        .collect();
    GradedLanguageId::from_terms(&terms)
}

/// Whether `language`'s catalogue lexicon holds `token` as a headword, spelling
/// or inflection.
fn lexicon_holds(catalog: &Catalog, language: &Language, token: &str) -> bool {
    catalog
        .lexicon
        .iter()
        .filter(|entry| entry.language == language.code)
        .any(|entry| entry.match_word(token).is_some())
}

/// `numerator / denominator` rounded half up in integer arithmetic — the one
/// rounding per term FF-2 allows.
fn half_up(numerator: u64, denominator: u64) -> u64 {
    if denominator == 0 {
        return 0;
    }
    (numerator + denominator / 2) / denominator
}

#[cfg(test)]
mod tests {
    use super::grade_with;
    use crate::Catalog;
    use uast_core::LanguageTag;

    fn tag(code: &str) -> LanguageTag {
        code.parse().expect("a language tag")
    }

    fn grade(source: &str) -> uast_core::GradedLanguageId {
        grade_with(Catalog::builtin(), source)
    }

    /// The terms of `language` in `source`, or a panic naming the language.
    fn terms(source: &str, language: &str) -> (u32, u32, u32) {
        let graded = grade(source);
        let fit = graded
            .fits
            .iter()
            .find(|fit| fit.language == tag(language))
            .unwrap_or_else(|| panic!("{language} fits {source:?}"));
        (
            fit.terms.script.expect("script term"),
            fit.terms.orthography.expect("orthography term"),
            fit.terms.lexicon.expect("lexicon term"),
        )
    }

    #[test]
    fn at2_the_umlaut_sentence_decides_german_on_the_reported_terms() {
        // AT-2: 17 letters, three word tokens, `über` the one closed-class
        // token and German the one language that writes all 17 letters.
        let graded = grade("Über mögliche Größe.");
        assert_eq!(
            terms("Über mögliche Größe.", "de"),
            (2_033, 1_000_000, 333_333)
        );
        assert_eq!(terms("Über mögliche Größe.", "es"), (2_033, 823_529, 0));
        assert_eq!(terms("Über mögliche Größe.", "en"), (2_033, 764_706, 0));
        assert_eq!(graded.fit_ppm(&tag("de")), 481_933);
        assert_eq!(graded.fit_ppm(&tag("es")), 274_961);
        assert_eq!(graded.fit_ppm(&tag("en")), 255_354);
        assert!(graded.is_decided());
        assert_eq!(graded.decided_language(), Some(&tag("de")));
        // The runner-up is a language that writes ü and ö but not ß: 16 of 17
        // letters, zero lexicon credit.
        let runner_up = &graded.fits[1];
        assert_eq!(runner_up.terms.orthography, Some(941_176));
        assert!(graded.fits[0].fit_ppm - runner_up.fit_ppm >= 100_000);
    }

    #[test]
    fn at2_an_english_sentence_decides_on_its_closed_class_and_ascii_letters() {
        let graded = grade("The cat is on the mat.");
        let (script, orthography, lexicon) = terms("The cat is on the mat.", "en");
        assert_eq!(script, 2_033);
        assert_eq!(orthography, 1_000_000);
        // `the` twice is English's alone; `is` is shared with Dutch and `on`
        // with French, so each contributes its claimant share.
        assert_eq!(lexicon, 500_000);
        assert_eq!(graded.fit_ppm(&tag("en")), 556_007);
        assert!(graded.is_decided());
        assert_eq!(graded.decided_language(), Some(&tag("en")));
        for other in ["de", "es", "fr", "nl"] {
            assert!(
                graded.fit_ppm(&tag(other)) < graded.fit_ppm(&tag("en")),
                "{other} fits strictly lower"
            );
        }
    }

    #[test]
    fn at2_the_four_word_sentence_pins_the_closed_class_boundary() {
        // AT-2: one claimed token of four is 250_000 -> 444_896 (below the
        // floor); two is 500_000 -> 556_007 (decided). The shipped English list
        // claims `some` and `here`, so the fixture pins the decided case.
        let (_, _, lexicon) = terms("Just some words here.", "en");
        assert_eq!(lexicon, 500_000);
        let graded = grade("Just some words here.");
        assert_eq!(graded.fit_ppm(&tag("en")), 556_007);
        assert!(graded.is_decided());
        for other in ["de", "es", "fr", "nl"] {
            assert_eq!(graded.fit_ppm(&tag(other)), 333_785, "{other}");
        }
    }

    #[test]
    fn at3_kana_hangul_and_han_are_scored_as_the_spec_derives() {
        let kana = grade("こんにちは。");
        assert_eq!(kana.fit_ppm(&tag("ja")), 555_556);
        assert!(kana.is_decided());
        assert_eq!(kana.decided_language(), Some(&tag("ja")));
        let hangul = grade("안녕하세요.");
        assert_eq!(hangul.fit_ppm(&tag("ko")), 555_556);
        assert!(hangul.is_decided());
        assert_eq!(hangul.decided_language(), Some(&tag("ko")));
        // Han alone is claimed by Chinese and Japanese alike.
        let han = grade("你好。");
        assert_eq!(han.fit_ppm(&tag("zh")), 444_444);
        assert_eq!(han.fit_ppm(&tag("ja")), 444_444);
        assert!(!han.is_decided());
        assert_eq!(han.decided_language(), None);
    }

    #[test]
    fn at3_a_latin_tie_is_undecided_with_the_first_tag_as_leader() {
        let graded = grade("Zqxv wlrp bnt.");
        assert_eq!(graded.fits.len(), 492);
        assert!(graded.fits.iter().all(|fit| fit.fit_ppm == 333_785));
        assert!(!graded.is_decided());
        assert_eq!(graded.decided_language(), None);
        assert!(graded.fits.windows(2).all(|pair| {
            pair[0].fit_ppm == pair[1].fit_ppm && pair[0].language < pair[1].language
        }));
        // The leader is alphabetically first, which is a tie-break and not a
        // claim: no caller can read it as a decision (EE-4).
        assert_eq!(
            graded.leader().map(|fit| &fit.language),
            Some(&graded.fits[0].language)
        );
    }

    #[test]
    fn ff5_a_one_letter_latin_window_scores_452_and_is_not_thresholded_away() {
        let graded = grade("ß");
        assert_eq!(terms("ß", "en"), (2_033, 0, 0));
        assert_eq!(graded.fit_ppm(&tag("en")), 452);
        // German writes the letter, so it leads, and a one-letter window is
        // nowhere near a decision.
        assert_eq!(
            graded.leader().map(|fit| fit.language.clone()),
            Some(tag("de"))
        );
        assert_eq!(graded.fit_ppm(&tag("de")), 333_785);
        assert!(!graded.is_decided());
    }

    #[test]
    fn a_digit_run_or_punctuation_alone_has_no_terms_and_no_fits() {
        for source in ["12345", "!!!", "", "   "] {
            let graded = grade(source);
            assert!(graded.fits.is_empty(), "{source:?}");
            assert_eq!(graded.leader(), None, "{source:?}");
            assert!(!graded.is_decided(), "{source:?}");
        }
    }

    #[test]
    fn at4_term_availability_is_uniform_across_languages() {
        for source in [
            "The cat is on the mat.",
            "Über mögliche Größe.",
            "これは「The」です。",
            "你好。",
            "Zqxv wlrp bnt.",
            "ß",
            "12345",
            "",
        ] {
            let graded = grade(source);
            for fit in &graded.fits {
                let first = graded.fits[0].terms;
                assert_eq!(
                    (
                        fit.terms.script.is_some(),
                        fit.terms.orthography.is_some(),
                        fit.terms.lexicon.is_some(),
                        fit.terms.grammar.is_some(),
                    ),
                    (
                        first.script.is_some(),
                        first.orthography.is_some(),
                        first.lexicon.is_some(),
                        first.grammar.is_some(),
                    ),
                    "{source:?} must score every language on the same terms"
                );
                assert!(fit.terms.grammar.is_none(), "{source:?}: v1 has no grammar");
            }
        }
        // A window with no letters has no terms at all, and therefore no fits.
        assert!(grade("12345").fits.is_empty());
    }

    #[test]
    fn a_window_with_letters_but_no_closed_class_word_still_carries_some_zero() {
        let graded = grade("mkqx zvbp");
        assert!(!graded.fits.is_empty());
        assert_eq!(graded.fit_ppm(&tag("en")), 333_785);
        let leader = graded.leader().expect("a leader");
        assert_eq!(leader.terms.script, Some(2_033));
        assert_eq!(leader.terms.orthography, Some(1_000_000));
        assert_eq!(leader.terms.lexicon, Some(0));
        assert_eq!(leader.terms.grammar, None);
    }
}
