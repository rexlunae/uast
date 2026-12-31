//! The corner cases of Spanish, as the corpus records them.
//!
//! Spanish's corners are its inverted marks -- which open a question before
//! the sentence starts -- its tilde and diaeresis, and the dialect evidence a
//! matched form carries. The tree layer reads the marks as UAX #29 reads them,
//! and the sample says what that means for a sentence that opens with one.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{read_and_check, sentences, tokens};
use uast_natural_language::NaturalLanguageParser;

/// The sentence texts of `source`.
fn sentences_of(source: &str) -> Vec<String> {
    let tree = read_and_check("es", source);
    sentences(&tree, source)
}

/// The token texts of `source`.
fn tokens_of(source: &str) -> Vec<String> {
    let tree = read_and_check("es", source);
    tokens(&tree, source)
}

#[test]
fn an_inverted_question_mark_opens_the_sentence_and_the_closing_one_ends_it() {
    // `¿` is not a sentence boundary: it is the first token of the sentence it
    // opens, and the `?` is the last.
    let source = "¿Cómo estás? Muy bien.";
    let tree = read_and_check("es", source);
    assert_eq!(sentences(&tree, source), ["¿Cómo estás?", "Muy bien."]);
    let tokens = tokens_of(source);
    assert_eq!(tokens[0], "¿");
    assert_eq!(tokens[4], "?");
    // An inverted exclamation mark is the same, and a sentence may hold both.
    assert_eq!(
        sentences_of("¡Qué bonito! ¿No te parece?"),
        ["¡Qué bonito!", "¿No te parece?"]
    );
}

#[test]
fn the_tilde_and_the_diaeresis_are_letters() {
    assert_eq!(
        tokens_of("El pingüino vio a la cigüeña."),
        [
            "El",
            " ",
            "pingüino",
            " ",
            "vio",
            " ",
            "a",
            " ",
            "la",
            " ",
            "cigüeña",
            "."
        ]
    );
    assert_eq!(tokens_of("año"), ["año"]);
    // An accented capital keeps its accent and is still one token.
    assert_eq!(tokens_of("ÁNGELA"), ["ÁNGELA"]);
}

#[test]
fn an_abbreviation_is_a_title_and_a_sentence_as_it_is_in_english() {
    // The tree layer has no abbreviation list for any language, so the
    // Spanish title `Sr.` is read exactly as the English `Mr.` is.
    assert_eq!(
        sentences_of("El Sr. Gómez llegó tarde."),
        ["El Sr.", "Gómez llegó tarde."]
    );
}

#[test]
fn a_spanish_grouped_number_and_a_dialogue_dash_stay_whole_where_they_begin() {
    // The point groups and the comma fractions, and neither is a sentence
    // break: `3.775,56` is one token.
    assert_eq!(tokens_of("3.775,56"), ["3.775,56"]);
    assert_eq!(
        sentences_of("Costó 3.775,56 euros."),
        ["Costó 3.775,56 euros."]
    );
    // A dialogue dash opens the sentence after the full stop, and the full
    // stop inside the dash's parenthesis ends the sentence there.
    assert_eq!(
        sentences_of("—Ven aquí —dijo ella—. Ya voy."),
        ["—Ven aquí —dijo ella—.", "Ya voy."]
    );
}

#[test]
fn a_matched_form_carries_the_dialect_it_belongs_to() {
    // The built-in lexicon records `año` and `casa` as Spanish words with no
    // dialect, so the passage is decided for Spanish and no dialect is named.
    let analysis = NaturalLanguageParser::parse("año casa");
    assert!(!analysis.is_decided());
    assert_eq!(
        analysis.fits.leader().map(|fit| &fit.language),
        Some(&"es".parse().expect("es"))
    );
    let path = analysis.path.as_ref().expect("a path");
    assert_eq!(path.language.name, "Spanish");
    assert_eq!(path.dialect, None, "{:?}", path.dialect);
    // An English word whose form is British carries that dialect, and the one
    // whose form is American carries the other.
    let analysis = NaturalLanguageParser::parse("colour gotten");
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
    assert_eq!(dialects, [Some("en-GB"), Some("en-US")]);
}
