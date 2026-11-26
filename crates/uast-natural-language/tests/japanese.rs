//! Reading and writing Japanese, the language this crate's text layer was
//! least ready for.
//!
//! Japanese is written without spaces between words, so ICU's pieces are not
//! yet words; its clauses are read from particles rather than from order, so
//! the verb is last; and it has no articles and no agreement. Each of those is
//! a fact the crate now states -- in the profile, in a clause shape, in a
//! morphological layer -- and this file is the sentences they are measured on.
//!
//! ```text
//! 富士山は日本の活火山である。   Mount Fuji is an active volcano in Japan.
//! 山梨県と静岡県に跨る。         It spans Yamanashi and Shizuoka.
//! 富士山は活火山だ。            Mount Fuji is an active volcano.
//! ```

use uast_core::{DependencyAnalysis, LanguageBearing, LanguageTag, UniversalRelation};
use uast_natural_language::{
    Catalog, Chunker, DiscourseParser, JapaneseMorphology, LanguageProfile, Realizer,
};

fn japanese() -> LanguageTag {
    "ja".parse().expect("a language tag")
}

/// `text` read as Japanese with the crate's own seed, or the error it stopped
/// at.
fn read(text: &str) -> Result<DependencyAnalysis, String> {
    let catalog = Catalog::seed_japanese();
    let profile = LanguageProfile::japanese();
    let morphology = JapaneseMorphology::new(&catalog, &profile.case_marking);
    Chunker::new(&catalog, &profile)
        .analyse_with(text, &japanese(), &morphology)
        .map_err(|error| error.to_string())
}

/// The analysis written back as Japanese.
fn write(analysis: &DependencyAnalysis) -> String {
    Realizer::new(&Catalog::seed_japanese())
        .realize(analysis, &japanese(), &LanguageProfile::japanese())
        .expect("it writes")
        .text
}

/// `text` read and written again, which for a seed that holds the sentence is
/// the sentence.
fn round_trip(text: &str) -> String {
    write(&read(text).expect("it reads"))
}

/// The form, the relation, and the head's form of the word written `form`.
fn word(analysis: &DependencyAnalysis, form: &str) -> (String, String, Option<String>) {
    let at = analysis
        .words
        .iter()
        .position(|word| word.form == form)
        .unwrap_or_else(|| {
            panic!(
                "{form:?} is not a word of {:?}",
                analysis
                    .words
                    .iter()
                    .map(|word| word.form.as_str())
                    .collect::<Vec<_>>()
            )
        });
    let word = &analysis.words[at];
    (
        word.form.clone(),
        word.relation.to_string(),
        word.head.map(|head| analysis.words[head].form.clone()),
    )
}

#[test]
fn a_copular_sentence_reads_with_its_subject_and_predicate_nominal() {
    let analysis = read("富士山は日本の活火山である。").expect("it reads");
    // 富士山 is the subject, は its topic, 活火山 what the copula says of it,
    // and である the predicate -- the verb last.
    assert_eq!(
        word(&analysis, "富士山"),
        ("富士山".into(), "nsubj".into(), Some("ある".into()))
    );
    assert_eq!(
        word(&analysis, "は"),
        ("は".into(), "discourse".into(), Some("富士山".into()))
    );
    assert_eq!(
        word(&analysis, "日本"),
        ("日本".into(), "nmod".into(), Some("活火山".into()))
    );
    assert_eq!(
        word(&analysis, "の"),
        ("の".into(), "case".into(), Some("日本".into()))
    );
    assert_eq!(
        word(&analysis, "活火山"),
        ("活火山".into(), "cop".into(), Some("ある".into()))
    );
    let root = analysis.root().expect("one root");
    assert_eq!(analysis.words[root].form, "ある");
    assert_eq!(
        analysis.words[root].relation.relation,
        UniversalRelation::Root
    );
    analysis.check().expect("a tree");
}

#[test]
fn the_copular_sentence_is_written_back_unchanged() {
    assert_eq!(
        round_trip("富士山は日本の活火山である。"),
        "富士山は日本の活火山である。"
    );
}

#[test]
fn a_coordinated_subject_reads_with_its_particles_and_is_written_back() {
    let analysis = read("山梨県と静岡県に跨る。").expect("it reads");
    // The と coordinates, the に is the place the verb spans, and the verb is
    // last.
    assert_eq!(
        word(&analysis, "と"),
        ("と".into(), "cc".into(), Some("静岡県".into()))
    );
    assert_eq!(
        word(&analysis, "静岡県"),
        ("静岡県".into(), "conj".into(), Some("山梨県".into()))
    );
    assert_eq!(
        word(&analysis, "に"),
        ("に".into(), "case".into(), Some("静岡県".into()))
    );
    let root = analysis.root().expect("one root");
    assert_eq!(analysis.words[root].form, "跨る");
    analysis.check().expect("a tree");
    assert_eq!(
        round_trip("山梨県と静岡県に跨る。"),
        "山梨県と静岡県に跨る。"
    );
}

#[test]
fn a_copula_without_an_auxiliary_carries_on_its_nominal() {
    // だ is a verb in a Japanese tree: it carries on the noun before it, and
    // the noun is what the sentence says of the subject.
    let analysis = read("富士山は活火山だ。").expect("it reads");
    assert_eq!(
        word(&analysis, "活火山"),
        ("活火山".into(), "compound".into(), Some("だ".into()))
    );
    let root = analysis.root().expect("one root");
    assert_eq!(analysis.words[root].form, "だ");
    assert_eq!(round_trip("富士山は活火山だ。"), "富士山は活火山だ。");
}

#[test]
fn a_word_the_lexicon_does_not_have_is_named_rather_than_guessed() {
    let error = read("富士山は神秘的な山だ。").expect_err("it cannot read");
    assert!(
        error.contains("神秘") || error.contains("的") || error.contains("な"),
        "{error}"
    );
}

#[test]
fn the_pieces_are_morphemes_and_compounds_stay_whole() {
    let catalog = Catalog::seed_japanese();
    let profile = LanguageProfile::japanese();
    let morphology = JapaneseMorphology::new(&catalog, &profile.case_marking);
    let analysis = Chunker::new(&catalog, &profile)
        .analyse_with("富士山は日本の活火山である。", &japanese(), &morphology)
        .expect("it reads");
    // The predicate's morphemes: である is the copula's で and its ある.
    let predicate = analysis
        .words
        .iter()
        .find(|word| word.form == "ある")
        .expect("the predicate");
    let morphemes: Vec<(&str, Option<&str>)> = predicate
        .morphemes
        .iter()
        .map(|morpheme| (morpheme.form.as_str(), morpheme.gloss.as_deref()))
        .collect();
    assert_eq!(morphemes, [("ある", Some("AUX"))]);
    // 活火山 is a morpheme of the copula, and the copula is one word.
    let copula = analysis
        .words
        .iter()
        .find(|word| word.form == "で")
        .expect("the copula");
    let morphemes: Vec<(&str, Option<&str>)> = copula
        .morphemes
        .iter()
        .map(|morpheme| (morpheme.form.as_str(), morpheme.gloss.as_deref()))
        .collect();
    assert_eq!(morphemes, [("だ", Some("VERB"))]);
}

#[test]
fn a_listed_compound_is_one_word_however_the_segmenter_cut_it() {
    // ICU gives 山 体; the lexicon lists 山体, so the layer reads one word.
    let catalog = Catalog::seed_japanese();
    let profile = LanguageProfile::japanese();
    let morphology = JapaneseMorphology::new(&catalog, &profile.case_marking);
    let analysis = Chunker::new(&catalog, &profile)
        .analyse_with("山体だ。", &japanese(), &morphology)
        .expect("it reads");
    assert!(
        analysis.words.iter().any(|word| word.form == "山体"),
        "{:?}",
        analysis
            .words
            .iter()
            .map(|word| word.form.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn every_seed_detects_a_sentence_made_of_its_own_words() {
    for (catalog, text, expected) in [
        (
            Catalog::seed_english(),
            "The house is big.",
            "en".parse::<LanguageTag>().expect("a tag"),
        ),
        (
            Catalog::seed_spanish(),
            "La casa es grande.",
            "es".parse::<LanguageTag>().expect("a tag"),
        ),
        (
            Catalog::seed_japanese(),
            "富士山は日本の活火山である。",
            japanese(),
        ),
    ] {
        let tree = DiscourseParser::parse_detected_with(&catalog, text).expect("it parses");
        assert_eq!(
            tree.natural_language().expect("a tag"),
            Some(expected),
            "{text}"
        );
    }
}

#[test]
fn a_lexicon_of_dialects_names_each_language_once() {
    // Entries may carry a dialect (`en-GB`), and a language is named by the
    // first of its records, not once per dialect.
    let mut catalog = Catalog::seed_english();
    catalog.lexicon.push(uast_core::Lexeme {
        headword: "colour".to_string(),
        language: "en-GB".parse().expect("a tag"),
        upos: Some(uast_core::UPos::Noun),
        ..uast_core::Lexeme::default()
    });
    let named = catalog.with_languages();
    let english: Vec<_> = named
        .languages
        .iter()
        .filter(|language| {
            language
                .code
                .is_compatible_with(&"en".parse().expect("a tag"))
        })
        .collect();
    assert_eq!(english.len(), 1, "{:?}", named.languages);
}

#[test]
fn a_particle_marked_phrase_is_read_at_its_characters() {
    // Multi-byte text is walked a byte at a time only where a character
    // starts: a byte inside 富 is not a place a word begins.
    let catalog = Catalog::seed_japanese();
    let ja: LanguageTag = "ja".parse().expect("a tag");
    assert_eq!(catalog.words_in("富士山は", &ja), Some(2));
    assert_eq!(catalog.words_in("山体", &ja), Some(1));
    assert_eq!(catalog.words_in("ふじさん", &ja), None);
}

#[test]
fn a_lexicon_is_a_file_the_crate_opens() {
    // What `examples/build_lexicon` writes, this crate reads: a catalog goes
    // to JSON and comes back with its languages and its words.
    let catalog = Catalog::seed_japanese();
    let json = catalog.to_json().expect("it writes");
    let back = Catalog::from_json(&json).expect("it reads");
    assert_eq!(back, catalog);
    let profile = LanguageProfile::japanese();
    let morphology = JapaneseMorphology::new(&back, &profile.case_marking);
    let analysis = Chunker::new(&back, &profile)
        .analyse_with("富士山は活火山だ。", &japanese(), &morphology)
        .expect("it reads");
    let written = Realizer::new(&back)
        .realize(&analysis, &japanese(), &profile)
        .expect("it writes");
    assert_eq!(written.text, "富士山は活火山だ。");
}
