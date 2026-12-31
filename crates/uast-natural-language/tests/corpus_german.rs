//! The corner cases of German, as the corpus records them.
//!
//! German writes what no other language in the corpus writes: ß -- which
//! uppercases to SS and has no capital of its own -- an umlaut on three
//! vowels, a noun with a capital wherever it stands, and a compound noun
//! written as one word. It is a supported language the built-in catalog does
//! not name, so its detection is checked against its own seed, and its
//! profile is checked for what it states: the second position of the finite
//! verb, the particle of a separable verb, and the case a determiner takes from
//! its relation.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{read_and_check, sentences, tokens};
use uast_natural_language::LanguageProfile;

/// The token texts of `source`, read as German.
fn tokens_of(source: &str) -> Vec<String> {
    let tree = read_and_check("de", source);
    tokens(&tree, source)
}

/// The sentence texts of `source`, read as German.
fn sentences_of(source: &str) -> Vec<String> {
    let tree = read_and_check("de", source);
    sentences(&tree, source)
}

#[test]
fn the_sharp_s_and_the_umlauts_are_letters_of_one_character() {
    // ß is one character and one token, and so is each umlaut: a reader that
    // kept them as a letter and a combining mark would still be lossless, and
    // this says which it is.
    assert_eq!(
        tokens_of("Die Straße ist groß."),
        ["Die", " ", "Straße", " ", "ist", " ", "groß", "."]
    );
    assert_eq!("ß".chars().count(), 1);
    assert_eq!("ß".to_uppercase(), "SS", "the upper case of ß");
    assert_eq!(
        tokens_of("Über mögliche Größe."),
        ["Über", " ", "mögliche", " ", "Größe", "."]
    );
}

#[test]
fn a_compound_noun_and_the_capital_of_a_noun_are_inside_the_token() {
    // Haustür is Haus + Tür written as one word, and the capital is the letter
    // the word begins with: neither is a boundary.
    assert_eq!(tokens_of("Die Haustür."), ["Die", " ", "Haustür", "."]);
    assert_eq!(
        tokens_of("Der Hund sieht den Mann."),
        [
            "Der", " ", "Hund", " ", "sieht", " ", "den", " ", "Mann", "."
        ]
    );
}

#[test]
fn the_quotation_marks_of_the_script_are_tokens_of_their_own() {
    assert_eq!(
        tokens_of("Er sagte: „Ich komme.“"),
        [
            "Er", " ", "sagte", ":", " ", "„", "Ich", " ", "komme", ".", "“"
        ]
    );
    // The guillemets German also prints are a token each, and the full stop
    // stays outside the closing one as German writes it.
    assert_eq!(
        tokens_of("Sie rief »Hallo«."),
        ["Sie", " ", "rief", " ", "»", "Hallo", "«", "."]
    );
}

#[test]
fn a_german_number_is_written_with_a_point_between_groups_and_a_comma_before_its_fraction() {
    assert_eq!(
        tokens_of("Das kostet 3.775,56 Euro."),
        ["Das", " ", "kostet", " ", "3.775,56", " ", "Euro", "."]
    );
    // The prototype's format reads that number and writes it back unchanged.
    let number =
        uast_natural_language::Number::parse("3.775,56", &LanguageProfile::german().numbers)
            .expect("a German number");
    assert_eq!(number.write(&LanguageProfile::german().numbers), "3.775,56");
    assert_eq!(number.value.as_str(), "3775.56");
}

#[test]
fn the_german_profile_states_what_german_does_with_a_clause() {
    let profile = LanguageProfile::german();
    // Three genders and four cases are what its inflection table says: the
    // features a word of German is inflected for.
    assert!(
        profile
            .inflects
            .iter()
            .any(|feature| feature.as_str() == "Case"),
        "{:?}",
        profile.inflects
    );
    assert!(
        profile
            .inflects
            .iter()
            .any(|feature| feature.as_str() == "Gender"),
        "{:?}",
        profile.inflects
    );
    // A clause opens with its subject, as English's does: German's verb-second
    // position is an order rule within that shape, not another shape.
    assert_eq!(
        profile.clause_order,
        uast_natural_language::ClauseOrder::SubjectFirst
    );
    // The case a determiner takes is decided by the relation, which is why the
    // same noun is *der Hund* as a subject and *den Mann* as an object.
    let cases: Vec<String> = profile
        .case
        .iter()
        .map(|(_, feature)| feature.to_string())
        .collect();
    assert!(cases.iter().any(|case| case == "Case=Acc"), "{cases:?}");
    assert!(cases.iter().any(|case| case == "Case=Nom"), "{cases:?}");
    // German now states its preposition-article fusions (*zu dem* is *zum*),
    // but not Spanish's *de el* -> *del*.
    assert!(!profile.fusions.is_empty());
}

#[test]
fn german_is_named_by_its_own_seed_and_not_by_the_built_in_catalog() {
    // The built-in catalog does not hold German, so a German sentence is read
    // as a Latin one and not decided; the seed's own record names it.
    let source = "Der Hund sieht den Mann.";
    assert_eq!(
        uast_natural_language::NaturalLanguageParser::parse(source)
            .fits
            .decided_language(),
        Some(&corpus::tag("de"))
    );
    let (catalog, _) = corpus::seed("de").expect("a supported language");
    let tree = uast_natural_language::DiscourseParser::parse_detected_with(&catalog, source)
        .expect("it reads");
    assert_eq!(
        uast_core::LanguageBearing::natural_language(&tree).expect("a language"),
        Some(corpus::tag("de"))
    );
    assert_eq!(sentences_of(source).len(), 1);
}
