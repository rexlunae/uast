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

use uast_core::{FitTerms, GradedLanguageId, Language, LanguageTag, UPos, WritingSystem};
use unicode_normalization::UnicodeNormalization;

use crate::closed_class::ClosedClass;
use crate::letter_profile::LetterProfile;
use crate::{Catalog, words};

/// The score of `source` against `catalog`.
pub(crate) fn grade_with(catalog: &Catalog, source: &str) -> GradedLanguageId {
    let normalized: String = source.nfc().collect();
    let tokens: Vec<&str> = words::pieces(&normalized)
        .into_iter()
        .filter(|piece| piece.word_like)
        .map(|piece| piece.text)
        .collect();
    let lettered: Vec<&str> = tokens
        .iter()
        .copied()
        .filter(|token| token.chars().any(char::is_alphabetic))
        .collect();
    let letters: Vec<char> = normalized.chars().filter(|c| c.is_alphabetic()).collect();
    let scripted: Vec<WritingSystem> = letters
        .iter()
        .filter_map(|letter| WritingSystem::of(*letter))
        .collect();
    let catalog_has_scripts = catalog
        .languages
        .iter()
        .any(|language| !language_for_script(language).scripts.is_empty());
    let script_evidence = catalog_has_scripts && !scripted.is_empty();
    let orthography_evidence = catalog_has_scripts && !letters.is_empty();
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
                .filter(|language| language_for_script(language).script(system).is_some())
                .count();
            claims.push((system.clone(), count));
        }
    }
    // Each lettered token's claimants: the closed classes that list it and the
    // language lexicons that hold it as a content word. A word shared by two
    // languages is credited half to each rather than to whichever was listed
    // first, and a language's own closed-class match is never also counted as
    // content credit for that language.
    let default_folded: Vec<String> = lettered
        .iter()
        .map(|token| token.to_lowercase().nfc().collect())
        .collect();
    let turkic_folded: Vec<String> = lettered.iter().map(|token| fold_turkic(token)).collect();
    let content_claimants: Vec<usize> = lettered
        .iter()
        .enumerate()
        .map(|(index, token)| {
            catalog
                .languages
                .iter()
                .filter(|language| {
                    let closed_word = folded_for(
                        &language.code,
                        &default_folded[index],
                        &turkic_folded[index],
                    );
                    content_lexicon_holds(catalog, language, token, closed_word)
                })
                .count()
        })
        .collect();
    let closed_claimants: Vec<usize> = (0..lettered.len())
        .map(|index| {
            catalog
                .languages
                .iter()
                .filter(|language| {
                    let closed_word = folded_for(
                        &language.code,
                        &default_folded[index],
                        &turkic_folded[index],
                    );
                    ClosedClass::holds(&language.code, closed_word)
                })
                .count()
        })
        .collect();

    let terms: Vec<(LanguageTag, FitTerms)> = catalog
        .languages
        .iter()
        .map(|language| {
            let script_language = language_for_script(language);
            let script = script_evidence.then(|| {
                let mut fractions: Vec<(u64, u64)> = Vec::new();
                for letter in &letters {
                    if let Some(system) = WritingSystem::of(*letter)
                        && script_language.script(&system).is_some()
                    {
                        let count = claims
                            .iter()
                            .find(|(seen, _)| *seen == system)
                            .map_or(0, |(_, count)| *count as u64);
                        if count > 0 {
                            fractions.push((1, count));
                        }
                    }
                }
                scaled_ppm(&fractions, letters.len() as u64)
            });
            let orthography = orthography_evidence.then(|| {
                let written = letters
                    .iter()
                    .filter(|letter| LetterProfile::writes(script_language, **letter))
                    .count() as u64;
                half_up(written * 1_000_000, letters.len() as u64) as u32
            });
            let lexicon = lexicon_evidence.then(|| {
                let mut fractions: Vec<(u64, u64)> = Vec::new();
                for (index, token) in lettered.iter().enumerate() {
                    let closed_word = folded_for(
                        &language.code,
                        &default_folded[index],
                        &turkic_folded[index],
                    );
                    let closed_count = closed_claimants[index];
                    if closed_count > 0 && ClosedClass::holds(&language.code, closed_word) {
                        fractions.push((1, closed_count as u64));
                    }
                    let content_count = content_claimants[index];
                    if content_count > 0
                        && content_lexicon_holds(catalog, language, token, closed_word)
                    {
                        fractions.push((1, (content_count as u64) * 4));
                    }
                }
                scaled_ppm(&fractions, lettered.len() as u64)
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

/// Resolves the script-bearing `Language` record for `language`: uses the
/// catalogue's own scripts when present, and falls back to the built-in
/// catalogue's script record for word-only seed catalogues (`record.scripts`
/// cleared by `language_record`). Constructed/unknown languages absent from
/// `Catalog::builtin()` keep empty scripts.
fn language_for_script(language: &Language) -> &Language {
    if !language.scripts.is_empty() {
        return language;
    }
    Catalog::builtin()
        .language(&language.code)
        .unwrap_or(language)
}

/// The base language subtag of `tag` (e.g. `en` for both `en` and `en-GB`).
fn base_tag(tag: &LanguageTag) -> &str {
    tag.as_str().split('-').next().unwrap_or_default()
}

/// Whether `language` uses Turkic `İ`/`I` case folding.
fn is_turkic(language: &LanguageTag) -> bool {
    matches!(base_tag(language), "tr" | "az" | "gag" | "crh")
}

/// Folds `token` using Turkic `İ -> i` and `I -> ı` rules, normalized to NFC.
fn fold_turkic(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    for ch in token.chars() {
        match ch {
            'İ' => out.push('i'),
            'I' => out.push('ı'),
            other => out.extend(other.to_lowercase()),
        }
    }
    out.nfc().collect()
}

/// Selects the precomputed folded word matching `language`'s casing rules.
fn folded_for<'a>(language: &LanguageTag, default: &'a str, turkic: &'a str) -> &'a str {
    if is_turkic(language) { turkic } else { default }
}

/// Whether a lexicon entry tagged `entry_language` belongs to `language`.
fn entry_belongs_to(catalog: &Catalog, entry_language: &LanguageTag, language: &Language) -> bool {
    *entry_language == language.code
        || language
            .dialects
            .iter()
            .any(|dialect| dialect.tag == *entry_language)
        || (base_tag(entry_language) == language.code.as_str()
            && !catalog
                .languages
                .iter()
                .any(|other| other.code == *entry_language))
}

/// Whether a UD part-of-speech tag names an open-class content word.
fn is_content_upos(upos: UPos) -> bool {
    matches!(
        upos,
        UPos::Adj | UPos::Adv | UPos::Intj | UPos::Noun | UPos::Propn | UPos::Verb
    )
}

/// Whether `language`'s catalogue lexicon holds `token` as a content word.
///
/// Closed-class matches for the same language are excluded so a function word
/// listed in a general-purpose lexicon never receives both closed-class and
/// content credit.
fn content_lexicon_holds(
    catalog: &Catalog,
    language: &Language,
    token: &str,
    closed_word: &str,
) -> bool {
    if ClosedClass::holds(&language.code, closed_word) {
        return false;
    }
    catalog
        .lexicon
        .iter()
        .filter(|entry| entry_belongs_to(catalog, &entry.language, language))
        .filter(|entry| entry.upos.is_none_or(is_content_upos))
        .any(|entry| entry.match_word(token).is_some())
}

/// Greatest common divisor for exact fraction reduction.
fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let rem = a % b;
        a = b;
        b = rem;
    }
    a
}

/// Computes `round_half_up(1_000_000 * sum(w / d) / divisor)`, capped at
/// `1_000_000`, rounding once at the end of the term.
fn scaled_ppm(fractions: &[(u64, u64)], divisor: u64) -> u32 {
    if divisor == 0 || fractions.is_empty() {
        return 0;
    }
    // Combine duplicate denominators first to keep exact fractions small.
    let mut grouped: Vec<(u64, u64)> = Vec::new();
    for &(weight, denom) in fractions {
        if denom == 0 || weight == 0 {
            continue;
        }
        if let Some((_, existing_weight)) = grouped.iter_mut().find(|(d, _)| *d == denom) {
            *existing_weight = existing_weight.saturating_add(weight);
        } else {
            grouped.push((denom, weight));
        }
    }
    if grouped.is_empty() {
        return 0;
    }
    let exact: Option<u32> = (|| {
        let mut num: u128 = 0;
        let mut den: u128 = 1;
        for &(d, w) in &grouped {
            let mut w128 = w as u128;
            let mut d128 = d as u128;
            let g0 = gcd(w128, d128);
            w128 /= g0;
            d128 /= g0;
            let g1 = gcd(den, d128);
            let den_div = den / g1;
            let d_div = d128 / g1;
            let lhs = num.checked_mul(d_div)?;
            let rhs = w128.checked_mul(den_div)?;
            num = lhs.checked_add(rhs)?;
            den = den_div.checked_mul(d128)?;
            let g2 = gcd(num, den);
            num /= g2;
            den /= g2;
        }
        let div128 = divisor as u128;
        let g_div = gcd(num, div128);
        let num_r = num / g_div;
        let div_r = div128 / g_div;
        let scale: u128 = 1_000_000;
        let g_scale = gcd(scale, den);
        let scale_r = scale / g_scale;
        let den_r = den / g_scale;
        let top = num_r.checked_mul(scale_r)?;
        let bot = den_r.checked_mul(div_r)?;
        let rounded = top.checked_add(bot / 2)? / bot;
        Some(rounded.min(1_000_000) as u32)
    })();
    if let Some(value) = exact {
        return value;
    }
    // High-precision fixed-point fallback when the exact LCM exceeds `u128`.
    const SCALE: u128 = 1_000_000_000_000_000_000;
    let mut sum: u128 = 0;
    for &(d, w) in &grouped {
        let d128 = d as u128;
        sum = sum.saturating_add(((w as u128).saturating_mul(SCALE) + d128 / 2) / d128);
    }
    let bot = (divisor as u128).saturating_mul(SCALE);
    ((sum.saturating_mul(1_000_000).saturating_add(bot / 2)) / bot).min(1_000_000) as u32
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

    #[test]
    fn nfd_and_nfc_german_sentences_produce_identical_fits() {
        use unicode_normalization::UnicodeNormalization;
        let nfc = "Über mögliche Größe.";
        let nfd: String = nfc.nfd().collect();
        assert_ne!(nfc, nfd);
        let graded_nfc = grade(nfc);
        let graded_nfd = grade(&nfd);
        assert_eq!(graded_nfc, graded_nfd);
        assert_eq!(graded_nfd.decided_language(), Some(&tag("de")));
        assert_eq!(graded_nfd.fit_ppm(&tag("de")), 481_933);
    }

    #[test]
    fn dialect_lexeme_entries_credit_their_base_catalogue_language() {
        let catalog = Catalog {
            languages: Vec::new(),
            lexicon: vec![uast_core::Lexeme {
                headword: "park".to_string(),
                language: tag("en-GB"),
                upos: Some(uast_core::UPos::Noun),
                ..uast_core::Lexeme::default()
            }],
        }
        .with_languages();
        let graded = grade_with(&catalog, "park");
        let fit = graded
            .fits
            .iter()
            .find(|fit| fit.language == tag("en"))
            .expect("en fits park");
        assert_eq!(fit.terms.lexicon, Some(250_000));
    }

    #[test]
    fn function_words_in_the_lexicon_do_not_receive_content_bonus() {
        let catalog = Catalog::seed_english();
        let graded = grade_with(&catalog, "The cobalt glaciers shimmer");
        let fit = graded
            .fits
            .iter()
            .find(|fit| fit.language == tag("en"))
            .expect("en fits sentence");
        assert_eq!(fit.terms.lexicon, Some(250_000));
    }

    #[test]
    fn script_and_lexicon_terms_round_once_at_the_end() {
        let content_graded = grade("Color spreads across vast open skies");
        let content_en = content_graded
            .fits
            .iter()
            .find(|fit| fit.language == tag("en"))
            .expect("en fits sentence");
        assert_eq!(content_en.terms.lexicon, Some(41_667));
        assert_eq!(content_en.fit_ppm, 352_304);

        let mixed_script = grade("aж");
        let mixed_en = mixed_script
            .fits
            .iter()
            .find(|fit| fit.language == tag("en"))
            .expect("en fits mixed script");
        assert_eq!(mixed_en.terms.script, Some(1_016));
    }

    #[test]
    fn bashkir_tatar_and_turkic_dotted_i_score_with_their_native_profiles() {
        assert_eq!(terms("Башҡорт", "ba").1, 1_000_000);
        assert_eq!(terms("Сәлам", "tt").1, 1_000_000);
        assert_eq!(terms("İstanbul", "tr").1, 1_000_000);
        assert_eq!(terms("İstanbul", "az").1, 1_000_000);
        assert_eq!(terms("İstanbul", "en").1, 875_000);
        assert_eq!(terms("kiyat", "gag").1, 1_000_000);
        assert_eq!(terms("KİYAT", "gag").1, 1_000_000);
        assert_eq!(terms("KİYAT", "en").1, 800_000);
        assert_eq!(terms("KİYAT", "kaa").1, 800_000);
        assert_eq!(terms("dağ", "gag").1, 666_667);
        assert_eq!(terms("dağ", "tr").1, 1_000_000);
    }

    #[test]
    fn seed_catalogs_decide_korean_and_german_with_builtin_script_fallback() {
        let german = grade_with(&Catalog::seed_german(), "Der Hund sieht den Mann.");
        assert_eq!(german.decided_language(), Some(&tag("de")));

        let korean = grade_with(&Catalog::seed_korean(), "아이가 책을 읽는다.");
        assert_eq!(korean.decided_language(), Some(&tag("ko")));

        let klingon = Catalog {
            languages: vec![uast_core::Language {
                name: "Klingon".to_string(),
                code: tag("tlh"),
                family: uast_core::LanguageFamily::Constructed,
                lineage: Vec::new(),
                dialects: Vec::new(),
                scripts: Vec::new(),
            }],
            lexicon: vec![uast_core::Lexeme {
                headword: "nuqneH".to_string(),
                language: tag("tlh"),
                ..uast_core::Lexeme::default()
            }],
        };
        let tlh = grade_with(&klingon, "nuqneH");
        let fit = tlh
            .fits
            .iter()
            .find(|fit| fit.language == tag("tlh"))
            .expect("tlh fits nuqneH");
        assert_eq!(fit.terms.script, None);
        assert_eq!(fit.terms.orthography, None);
        assert_eq!(fit.fit_ppm, 250_000);
        assert!(!tlh.is_decided());
    }
}
