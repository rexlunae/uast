//! The corner cases of Indonesian, as the corpus records them.
//!
//! Indonesian is shaped like English and inflects like Chinese: nothing agrees,
//! nothing takes a case, and the verb is one word for every subject and every
//! tense. Its corners for this layer are reduplication written with a hyphen,
//! the demonstrative written after its noun, and the prefixes written against
//! the root, which make a verb one token however many morphemes it holds.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{read_and_check, sentences, tokens};

/// The token texts of `source`, read as Indonesian.
fn tokens_of(source: &str) -> Vec<String> {
    let tree = read_and_check("id", source);
    tokens(&tree, source)
}

/// The sentence texts of `source`, read as Indonesian.
fn sentences_of(source: &str) -> Vec<String> {
    let tree = read_and_check("id", source);
    sentences(&tree, source)
}

#[test]
fn reduplication_is_written_with_a_hyphen_and_the_hyphen_is_a_token_between_two() {
    // The hyphen does not join two words into one: a reader that kept
    // rumah-rumah whole would have the joined word the tree does not contain,
    // and a.reader that split it without the hyphen would lose a byte.
    assert_eq!(tokens_of("rumah-rumah"), ["rumah", "-", "rumah"]);
    assert_eq!(
        tokens_of("Rumah-rumah itu besar."),
        ["Rumah", "-", "rumah", " ", "itu", " ", "besar", "."]
    );
}

#[test]
fn a_prefix_is_written_against_its_root_and_makes_one_token() {
    // me- + lihat is melihat, one token: this layer splits no morpheme off a
    // spaced token, so the verb is one word.
    assert_eq!(
        tokens_of("Kucing itu melihat tikus."),
        ["Kucing", " ", "itu", " ", "melihat", " ", "tikus", "."]
    );
    assert_eq!(tokens_of("melihat"), ["melihat"]);
}

#[test]
fn a_demonstrative_is_a_token_after_the_noun_it_marks_and_a_question_tag_is_a_word() {
    assert_eq!(tokens_of("Buku itu."), ["Buku", " ", "itu", "."]);
    assert_eq!(
        sentences_of("Kamu sudah makan, bukan?"),
        ["Kamu sudah makan, bukan?"]
    );
}

#[test]
fn a_decimal_comma_stays_inside_its_number_and_a_lone_number_is_no_language() {
    // 1,5 is one number written the way this language writes one, and the tree
    // takes it as one token.
    assert_eq!(
        tokens_of("Harga 1,5 juta rupiah."),
        ["Harga", " ", "1,5", " ", "juta", " ", "rupiah", "."]
    );
    // A passage with no letter in it names no language: a number is not
    // evidence for any.
    let analysis = uast_natural_language::NaturalLanguageParser::parse("12345");
    assert!(
        analysis.hypotheses.is_empty(),
        "{:?}",
        analysis
            .hypotheses
            .iter()
            .map(|hypothesis| hypothesis.tag().as_str().to_string())
            .collect::<Vec<_>>()
    );
}
