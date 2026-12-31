//! The corner cases of Swahili, as the corpus records them.
//!
//! Swahili is written with spaces, in the Latin script, and its verbs are
//! agglutinative: ninasoma is ni- *I* + -na- *present* + -soma *read*, one
//! word. Nothing in the text separates the prefixes from the stem, so the verb
//! is one token, and a clause whose subject the verb carries may write the
//! free pronoun or leave it out.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{read_and_check, sentences, tokens};

/// The token texts of `source`, read as Swahili.
fn tokens_of(source: &str) -> Vec<String> {
    let tree = read_and_check("sw", source);
    tokens(&tree, source)
}

/// The sentence texts of `source`, read as Swahili.
fn sentences_of(source: &str) -> Vec<String> {
    let tree = read_and_check("sw", source);
    sentences(&tree, source)
}

#[test]
fn an_agglutinated_verb_is_one_token_however_many_morphemes_it_holds() {
    assert_eq!(
        tokens_of("Mimi ninasoma kitabu."),
        ["Mimi", " ", "ninasoma", " ", "kitabu", "."]
    );
    // The negative and the past are written inside the verb too: one token
    // each, and no prefix is a word of its own.
    assert_eq!(tokens_of("Sikuzisoma."), ["Sikuzisoma", "."]);
    assert_eq!(
        tokens_of("Nilisoma kitabu jana."),
        ["Nilisoma", " ", "kitabu", " ", "jana", "."]
    );
}

#[test]
fn a_number_before_its_noun_is_a_token_and_a_question_ends_a_sentence() {
    assert_eq!(
        tokens_of("Watu watatu wamefika."),
        ["Watu", " ", "watatu", " ", "wamefika", "."]
    );
    assert_eq!(
        sentences_of("Habari, rafiki! Hujambo?"),
        ["Habari, rafiki!", "Hujambo?"]
    );
    assert_eq!(
        sentences_of("Mashariki iko wazi.\u{2029}Magharibi ina mvua."),
        ["Mashariki iko wazi.", "Magharibi ina mvua."]
    );
}

#[test]
fn swahili_latin_letters_tell_it_from_no_other_language_without_a_lexicon_word() {
    // Nothing in the Latin script tells Swahili from English, so a passage of
    // its letters and none of its words is not decided; one word of its
    // lexicon, `kitabu`, decides it.
    let analysis = uast_natural_language::NaturalLanguageParser::parse("Habari, rafiki!");
    assert!(!analysis.is_decided());
    let analysis = uast_natural_language::NaturalLanguageParser::parse("kitabu");
    assert!(!analysis.is_decided());
    assert_eq!(
        analysis
            .best()
            .map(|hypothesis| hypothesis.tag().as_str().to_string()),
        Some("sw".to_string())
    );
}
