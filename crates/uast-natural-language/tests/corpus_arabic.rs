//! The corner cases of Modern Standard Arabic, as the corpus records them.
//!
//! Arabic is an abjad written right to left: the short vowels are harakat, the
//! marks above and below the consonants, and modern written Arabic leaves them
//! out. The text is held in logical order -- the order it is read and spoken in
//! -- and no direction is stored anywhere, so a display layer lays it out. Its
//! corners for this layer are the article ال written against its noun, the
//! tatweel that stretches a word without changing it, the Arabic comma and
//! semicolon, and the Arabic-Indic digits.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{read_and_check, sentences, tokens};

/// The token texts of `source`, read as Arabic.
fn tokens_of(source: &str) -> Vec<String> {
    let tree = read_and_check("ar", source);
    tokens(&tree, source)
}

/// The sentence texts of `source`, read as Arabic.
fn sentences_of(source: &str) -> Vec<String> {
    let tree = read_and_check("ar", source);
    sentences(&tree, source)
}

#[test]
fn the_article_is_written_against_its_noun_and_is_never_a_word_of_its_own() {
    // الكتاب is *the book*, one token, and there is no token for *the*.
    assert_eq!(tokens_of("الكتاب جديد."), ["الكتاب", " ", "جديد", "."]);
    // A verbal clause opens with its verb, and the order of the tokens is the
    // logical order: the verb, then its subject, then its object.
    assert_eq!(
        tokens_of("يقرأ الطفل الكتاب."),
        ["يقرأ", " ", "الطفل", " ", "الكتاب", "."]
    );
}

#[test]
fn a_tatweel_stretches_a_word_without_making_it_two() {
    let stretched = tokens_of("مرحـــبا.");
    assert_eq!(stretched, ["مرحـــبا", "."]);
    // The letters are the same letters: stripping the tatweel from the token
    // gives the word as it is written without one.
    assert_eq!(
        stretched[0].replace('\u{640}', ""),
        "مرحبا",
        "{:?}",
        stretched[0]
    );
}

#[test]
fn the_arabic_comma_and_semicolon_are_not_the_latin_ones() {
    // ، and ؛ are punctuation of this script, as `?` here is a mark the script
    // shares; the comma ends a phrase and not a sentence.
    assert_eq!(
        tokens_of("مرحبا، كيف حالك؟"),
        ["مرحبا", "،", " ", "كيف", " ", "حالك", "؟"]
    );
    assert_eq!(sentences_of("سافر؛ ثم عاد؟"), ["سافر؛ ثم عاد؟"]);
    assert_eq!(
        sentences_of("أنا طالب. هل أنت بخير؟"),
        ["أنا طالب.", "هل أنت بخير؟"]
    );
}

#[test]
fn arabic_indic_digits_are_digits_of_their_own() {
    // ٢٠٢٤ is one run of digits, and it is no number this layer parses: the
    // number layer reads ASCII digits, so the tree keeps the run as a token
    // and nothing tries to make a value of it.
    let tokens = tokens_of("عام ٢٠٢٤ م.");
    assert!(tokens.contains(&"٢٠٢٤".to_string()), "{tokens:?}");
}

#[test]
fn a_harakat_is_one_cluster_with_the_letter_before_it_and_a_lam_alif_ligature_is_one_letter() {
    // The vocalized line is read letter for letter, marks and all: كَتَبَ is
    // six characters and one token, and no mark is a token of its own.
    let vocalized = tokens_of("كَتَبَ الطَّالِبُ.");
    assert_eq!(vocalized[0], "كَتَبَ", "{vocalized:?}");
    assert_eq!(vocalized[0].chars().count(), 6);
    // The ligature لا is one character rather than two letters, and the
    // segmenter keeps it with the word it is in.
    let tokens = tokens_of("لا شيء هنا.");
    assert_eq!(tokens[0], "لا");
    assert_eq!(tokens[0].chars().count(), 2);
}

#[test]
fn arabic_shares_its_script_with_persian_and_urdu_so_a_letter_names_no_language() {
    // The built-in catalog now holds Persian and Urdu beside Arabic, and all
    // three write the Arabic script: a passage of Arabic letters and none of
    // its words is the shared default of three languages, and the analysis
    // reports all three rather than deciding.
    let analysis = uast_natural_language::NaturalLanguageParser::parse("مرحبا");
    assert!(!analysis.is_decided());
    let tags: Vec<&str> = analysis
        .hypotheses
        .iter()
        .map(|hypothesis| hypothesis.tag().as_str())
        .collect();
    // Every language of the catalog that writes the Arabic script claims it, and
    // more join as the catalog grows: hold the three the test is about.
    for tag in ["ar", "fa", "ur"] {
        assert!(
            tags.contains(&tag),
            "{tag} claims the Arabic script: {tags:?}"
        );
    }
    // One Arabic headword decides it: `كتاب` is Arabic's word.
    let analysis = uast_natural_language::NaturalLanguageParser::parse("كتاب");
    assert!(analysis.is_decided());
    assert_eq!(
        analysis
            .best()
            .map(|hypothesis| hypothesis.tag().as_str().to_string()),
        Some("ar".to_string())
    );
    // A single letter is no evidence either way.
    let analysis = uast_natural_language::NaturalLanguageParser::parse("ب");
    assert!(!analysis.is_decided());
}
