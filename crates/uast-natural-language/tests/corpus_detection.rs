//! Detection over the corpus: which language the analysis names, and what it
//! says when it will not decide.
//!
//! The scoring rules are stated in `natural_language_parser.rs` and each has a
//! test in the crate. What the corpus adds is the text: these are the passage
//! shapes a caller meets -- a sentence with one known word in it, a passage
//! that is entirely in its seed, one whose script alone decides, and one whose
//! evidence is shared by two languages -- read through the detector as a whole.
//!
//! The detector is small on purpose (eight languages, thirteen headwords), so
//! most of the corpus is *not* detected as its own language, and the tests say
//! so where that is the expected answer rather than a failure: a detector that
//! guessed English at a Cambodian sentence would be a worse detector.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{analysis_matches_tree, manifest, supported, tag, texts};
use uast_core::LanguageBearing;
use uast_natural_language::{Catalog, DiscourseParser, NaturalLanguageParser};

/// The best hypothesis's tag, and whether the analysis decided.
fn detected(source: &str) -> (Option<String>, bool) {
    let analysis = NaturalLanguageParser::parse(source);
    (
        analysis
            .best()
            .map(|hypothesis| hypothesis.tag().as_str().to_string()),
        analysis.is_decided(),
    )
}

/// What the analysis says about a text, for a message: the ranked tags and,
/// beside them, the graded fits (FF-7 — the one number it reports).
fn ranking(source: &str) -> String {
    let analysis = NaturalLanguageParser::parse(source);
    let tags: Vec<&str> = analysis
        .hypotheses
        .iter()
        .map(|hypothesis| hypothesis.tag().as_str())
        .collect();
    let fits: Vec<String> = analysis
        .fits
        .fits
        .iter()
        .take(3)
        .map(|fit| format!("{}={}", fit.language, fit.fit_ppm))
        .collect();
    format!(
        "ranked {tags:?}, fits {fits:?}, decided {}",
        analysis.is_decided()
    )
}

#[test]
fn the_analysis_and_the_tree_read_the_same_words_of_every_text() {
    for entry in manifest() {
        for text in texts(entry.file) {
            analysis_matches_tree(entry.tag, text, Catalog::builtin());
        }
    }
}

#[test]
fn a_seed_names_a_sentence_made_entirely_of_its_own_words() {
    // The least a supported language must do: a text of its lexicon, with
    // nothing else in it, is named -- and named by its record, not by a guess
    // about its script, because `is_decided` is what a caller acts on.
    //
    // The catalog is the built-in one. The seed catalogs show the same thing
    // for the languages that do not record a script their own character
    // entries claim (see `a_seed_capitalizes_its_own_module_where_the_record_does_not`),
    // and this test is about the detector a caller gets without passing one.
    let sentences = [
        (
            "en",
            "colour learnt centre organise aluminium gotten",
            false,
        ),
        ("es", "año casa", false),
        ("ja", "猫", true),
        ("zh", "人 大 的 。", true),
        ("id", "rumah", false),
        ("sw", "kitabu", false),
        ("ar", "كتاب", true),
    ];
    for (code, sentence, expect_decided) in sentences {
        let analysis = NaturalLanguageParser::parse(sentence);
        assert_eq!(
            analysis.is_decided(),
            expect_decided,
            "{code}: {sentence:?} decision mismatch: {order:?}",
            order = ranking(sentence)
        );
        assert_eq!(
            analysis
                .best()
                .map(|hypothesis| hypothesis.tag().as_str().to_string()),
            Some(code.to_string()),
            "{sentence:?}"
        );
        assert_eq!(
            analysis
                .path
                .as_ref()
                .map(|path| path.language.code.as_str()),
            Some(code),
            "{sentence:?}"
        );
    }
    // The dialects of the matched forms are the English ones the lexicon
    // records: `colour` is Great Britain's and `gotten` is the United States'.
    let analysis = NaturalLanguageParser::parse("colour colour gotten");
    let dialects: Vec<Option<&str>> = analysis
        .words
        .iter()
        .map(|word| {
            word.lexeme
                .as_ref()
                .and_then(|lexeme| lexeme.dialect.as_ref())
                .map(|dialect| dialect.as_str())
        })
        .collect();
    assert_eq!(
        dialects,
        [Some("en-GB"), Some("en-GB"), Some("en-US")],
        "{:?}",
        ranking("colour colour gotten")
    );
}

#[test]
fn a_lexicon_match_outweighs_any_amount_of_script() {
    // R1: one headword of the built-in lexicon names its language, whatever
    // script the rest of the passage is in. A longer and longer Hebrew passage
    // does not displace the one English word in it, and Hebrew's own script
    // evidence -- now that the catalog names three languages of the Hebrew
    // script -- does not either.
    let long = "שלום עולם שלום עולם שלום עולם שלום עולם ".repeat(20);
    let source = format!("{long} colour");
    let (best, _) = detected(&source);
    assert_eq!(best.as_deref(), Some("en"), "the one word decides");
    // With no lexicon word at all the same passage is the shared default of
    // the scripts it holds: Hebrew and Yiddish, which share the Hebrew script,
    // with no finding between them.
    let analysis = NaturalLanguageParser::parse(&long);
    assert!(!analysis.is_decided());
    assert!(
        analysis
            .hypotheses
            .iter()
            .all(|hypothesis| !hypothesis.is_finding()),
        "{:?}",
        ranking(&long)
    );
}

#[test]
fn a_script_decides_only_where_no_lexicon_word_does() {
    // Han with no kana is Chinese, Han with kana is Japanese: the one place the
    // corpus has where a script alone names a language.
    assert_eq!(detected("我们今天去学校"), (Some("zh".to_string()), true));
    assert_eq!(detected("日本語の文章です"), (Some("ja".to_string()), true));
    // A passage of Han and kana is Japanese even though the Han could be
    // Chinese, and one of Han alone is Chinese even though the catalog's
    // Japanese record claims Han too.
    assert_eq!(detected("私は学生です"), (Some("ja".to_string()), true));
    // AT-3/EE-3: Han alone with no closed-class word ties zh and ja at 444_444
    // and stays undecided under FF-6/FF-7.
    assert_eq!(detected("银行"), (Some("zh".to_string()), false));
}

#[test]
fn two_languages_of_one_script_and_no_evidence_are_all_reported() {
    // A passage of the Latin script with no lexicon word in it cannot be told
    // for English from Spanish or German, and the analysis says so rather than
    // choosing: every language of the script is returned, with equal
    // confidence, and the leader is not a finding.
    let analysis = NaturalLanguageParser::parse("Zqxv wlrp.");
    assert!(!analysis.is_decided(), "{:?}", ranking("Zqxv wlrp."));
    let tags: Vec<&str> = analysis
        .hypotheses
        .iter()
        .map(|hypothesis| hypothesis.tag().as_str())
        .collect();
    let mut expected_latin: Vec<&str> = uast_natural_language::Catalog::builtin()
        .languages
        .iter()
        .filter(|language| {
            language
                .scripts
                .iter()
                .any(|script| script.system == uast_core::WritingSystem::Latin)
        })
        .map(|language| language.code.as_str())
        .collect();
    expected_latin.sort_unstable();
    assert_eq!(
        tags, expected_latin,
        "every Latin-script language in the built-in catalog, in tag order"
    );
    for required in ["de", "en", "es"] {
        assert!(tags.contains(&required), "missing {required} in {tags:?}");
    }
    assert!(
        analysis
            .hypotheses
            .iter()
            .all(|hypothesis| !hypothesis.is_finding())
    );
    // The one Han headword the catalog holds is Japanese, so a passage of Han
    // alone is reported between the two languages that write it.
    let analysis = NaturalLanguageParser::parse("猫");
    assert!(analysis.is_decided(), "{:?}", ranking("猫"));
    assert_eq!(
        analysis
            .best()
            .map(|hypothesis| hypothesis.tag().as_str().to_string()),
        Some("ja".to_string())
    );
    // A text with no letter in it is no word of any language here.
    let analysis = NaturalLanguageParser::parse("12345");
    assert!(
        analysis.hypotheses.is_empty() || !analysis.is_decided(),
        "a number named a language: {:?}",
        ranking("12345")
    );
}

#[test]
fn german_is_named_when_the_evidence_is_strong_and_the_catalog_holds_it() {
    // German is supported as a reader and a writer, and the built-in catalog
    // holds a German record. A German sentence is therefore named when the
    // evidence supports it: "Über mögliche Größe." carries letters no other
    // Latin-script language of the catalog writes, and the detector is sure of
    // it. A sentence whose German is only a matter of word order is not
    // decided, because nothing in the letters separates it from the languages
    // beside it.
    let (best, decided) = detected("Über mögliche Größe.");
    assert_eq!((best.as_deref(), decided), (Some("de"), true));

    // With a catalog that carries German's own words, the words do the work
    // and word order is no longer the only evidence.
    let (catalog, _) = corpus::seed("de").expect("a supported language");
    let analysis = NaturalLanguageParser::parse_with(&catalog, "Der Hund sieht den Mann.");
    assert!(
        analysis.is_decided(),
        "{}",
        ranking("Der Hund sieht den Mann.")
    );
    assert_eq!(
        analysis
            .best()
            .map(|hypothesis| hypothesis.tag().as_str().to_string()),
        Some("de".to_string())
    );
}

#[test]
fn a_tree_names_the_language_it_was_read_as_and_the_detector_s_name_when_decided() {
    // `parse_detected_with` writes the decided language into the root, and `und`
    // when the analysis is not decided: the tree says what the evidence says,
    // and does not guess between rivals.
    let (catalog, _) = corpus::seed("es").expect("a supported language");
    let tree = DiscourseParser::parse_detected_with(&catalog, "año y casa").expect("it reads");
    assert_eq!(
        tree.natural_language().expect("a language"),
        Some(tag("es"))
    );
    let tree = DiscourseParser::parse_detected("Zqxv wlrp.").expect("it reads");
    let language = tree.natural_language().expect("a language").expect("a tag");
    assert!(language.is_undetermined(), "{language}");
    // An empty text is `und` too: nothing is evidence for nothing.
    let tree = DiscourseParser::parse_detected("").expect("it reads");
    assert!(
        tree.natural_language()
            .expect("a language")
            .expect("a tag")
            .is_undetermined()
    );
}

#[test]
fn no_text_of_a_language_s_file_is_decided_as_another_language() {
    // A language's file is written in its language. Read with the language's
    // own seed catalog, no text of it is decided as another language. That is
    // the weaker statement the small seeds allow; the stronger one -- that a
    // text of the file is named as its own language -- is what
    // `a_seed_names_a_sentence_made_entirely_of_its_own_words` states for the
    // sentences it names.
    for entry in supported() {
        let (catalog, _) = corpus::seed(entry.tag).expect("a supported language");
        for text in texts(entry.file) {
            let analysis = NaturalLanguageParser::parse_with(&catalog, text);
            if let Some(best) = analysis.best()
                && analysis.is_decided()
            {
                assert_eq!(
                    best.tag(),
                    &tag(entry.tag),
                    "{text:?} of {} is decided as {}",
                    entry.file,
                    best.tag()
                );
            }
        }
    }
}

#[test]
fn a_detection_is_the_same_for_the_same_text_twice() {
    for entry in manifest() {
        for text in texts(entry.file) {
            assert_eq!(
                NaturalLanguageParser::parse(text),
                NaturalLanguageParser::parse(text),
                "{}: {text:?}",
                entry.tag
            );
        }
    }
}
