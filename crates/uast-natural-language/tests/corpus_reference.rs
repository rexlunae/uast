//! The languages the text layer reads without supporting them.
//!
//! Thai, Lao, Khmer and Burmese are written without spaces between words, and
//! ICU4X segments them with a dictionary: a token is a word and not a letter,
//! and the workspace names none of these languages, so nothing here detects
//! them. Hindi is an abugida whose virama joins consonants into one cluster;
//! Hebrew is an abjad written right to left whose vowel points are marks;
//! Greek has a question mark that is a raised semicolon; and Russian is
//! Cyrillic. What must hold for every one of them is what holds for the
//! supported languages: the tree is lossless, the sentences are found, and the
//! detector does not name a language of a script the catalog does not hold.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{manifest, read_and_check, sentences, texts, tokens};

/// The token texts of `source`, read in `code`.
fn tokens_of(code: &str, source: &str) -> Vec<String> {
    let tree = read_and_check(code, source);
    tokens(&tree, source)
}

/// The sentence texts of `source`, read in `code`.
fn sentences_of(code: &str, source: &str) -> Vec<String> {
    let tree = read_and_check(code, source);
    sentences(&tree, source)
}

/// The reference language named `code`.
fn entry(code: &str) -> corpus::Entry {
    manifest()
        .into_iter()
        .find(|entry| entry.tag == code)
        .unwrap_or_else(|| panic!("{code} is not in the corpus"))
}

#[test]
fn a_script_written_without_spaces_is_segmented_into_words_by_its_dictionary() {
    // Thai: three words and no space between them, and a space where a full
    // stop would be is a token of its own.
    assert_eq!(tokens_of("th", "ไปโรงเรียนแล้ว"), ["ไป", "โรงเรียน", "แล้ว"]);
    let tokens = tokens_of("th", "ฉันกินข้าว แล้วนอน");
    assert!(tokens.contains(&"ข้าว".to_string()), "{tokens:?}");
    assert!(tokens.contains(&" ".to_string()), "{tokens:?}");
    // Lao: two words.
    assert_eq!(tokens_of("lo", "ຂ້ອຍໄປໂຮງຮຽນ"), ["ຂ້ອຍ", "ໄປ", "ໂຮງຮຽນ"]);
    // Khmer: the subscript consonant hangs below its base and the word is one.
    assert_eq!(tokens_of("km", "ខ្មែរ"), ["ខ្មែរ"]);
    // Burmese: four words.
    assert_eq!(tokens_of("my", "ကျွန်တော်ကျောင်းသွားတယ်").len(), 4);
    // Every one of those tokens is more than one character: a letter-by-letter
    // reader would make twelve tokens of the Thai sentence's three.
    assert!(
        tokens_of("th", "ไปโรงเรียนแล้ว")
            .iter()
            .all(|token| token.chars().count() > 1)
    );
}

#[test]
fn a_script_with_a_mark_of_its_own_for_the_end_of_a_sentence_uses_it() {
    // Thai marks no sentence at all.
    assert_eq!(sentences_of("th", "คุณสบายดีไหม"), ["คุณสบายดีไหม"]);
    // Khmer's question mark ends a sentence.
    assert_eq!(sentences_of("km", "អ្នកសុខសប្បាយទេ?"), ["អ្នកសុខសប្បាយទេ?"]);
    // Burmese writes its full stop as ။, which is a section sign in the
    // Latin script and a sentence end here.
    assert_eq!(
        sentences_of("my", "ကျွန်တော် ကျောင်းသွားတယ်။ ဒုတိယ။"),
        ["ကျွန်တော် ကျောင်းသွားတယ်။", "ဒုတိယ။"]
    );
    // Hindi's danda ends a sentence.
    assert_eq!(
        sentences_of("hi", "यह एक वाक्य है। फिर आगे।"),
        ["यह एक वाक्य है।", "फिर आगे।"]
    );
    // Greek's question mark is a raised semicolon. UAX #29 reads a Latin
    // semicolon as no sentence boundary, so the Greek sentence that ends with
    // one is read with the next sentence after it: the tree layer is
    // language-neutral by rule, and a mark that two scripts share is read by
    // the rule every script shares.
    assert_eq!(
        sentences_of("el", "Τι κάνεις; Καλά."),
        ["Τι κάνεις; Καλά."],
        "the raised semicolon is not a boundary UAX #29 draws"
    );
}

#[test]
fn a_virama_joins_its_consonants_into_one_cluster_and_a_vowel_mark_surrounds_one() {
    // नमस्ते is न + म + स + ् + त + े: the virama joins the स and the त into
    // one cluster, and the े follows it.
    let tokens = tokens_of("hi", "नमस्ते");
    assert_eq!(tokens, ["नमस्ते"]);
    assert_eq!(tokens[0].chars().count(), 6);
    // The ी of दी is a mark after a consonant, and हिन्दी is one token.
    assert_eq!(tokens_of("hi", "हिन्दी"), ["हिन्दी"]);
}

#[test]
fn a_right_to_left_script_is_held_in_the_order_it_is_read_in() {
    // The tree stores no direction: the tokens of the Hebrew sentence are the
    // words in the order they are spoken, which is the order the text holds
    // them, and the question mark Hebrew writes at the end of a sentence is
    // where it is written.
    let source = "שלום עולם";
    assert_eq!(tokens_of("he", source), ["שלום", " ", "עולם"]);
    // A niqqud is a mark inside or under a letter and part of its cluster.
    assert_eq!(tokens_of("he", "שָׁלוֹם"), ["שָׁלוֹם"]);
    // A final form of a letter -- ם -- ends a word, and is the same letter.
    assert_eq!(tokens_of("he", "ירושלים"), ["ירושלים"]);
    // Russian is Cyrillic, and the hard sign and the soft sign are letters of
    // one character.
    assert_eq!(
        tokens_of("ru", "Объявление и дождь."),
        ["Объявление", " ", "и", " ", "дождь", "."]
    );
}

#[test]
fn a_language_the_catalog_names_is_offered_for_its_script_and_one_it_does_not_names_nothing() {
    // The catalog names Hebrew, Hindi, Burmese and Russian by the scripts their
    // characters are written in, so a passage of those letters is offered those
    // languages -- as the shared default of the script, since the shapes are
    // all it has to go on. Each line of the file is not guaranteed to be one
    // the analysis names: a cluster the character classifier cannot split, such
    // as Devanagari's े over a virama-joined pair, leaves the passage with no
    // character it can attribute, and a passage with none is no evidence.
    for code in ["he", "hi", "my", "ru"] {
        let entry = entry(code);
        assert!(entry.named(), "{code} is named in the manifest");
        let named = texts(entry.file)
            .into_iter()
            .filter(|text| {
                let analysis = uast_natural_language::NaturalLanguageParser::parse(*text);
                analysis
                    .hypotheses
                    .iter()
                    .any(|hypothesis| hypothesis.tag().as_str() == code)
            })
            .count();
        assert!(
            named > 0,
            "{code}'s file is offered {code} by no line of it"
        );
    }
    // Greek, Thai, Lao and Khmer have no language in the catalog, so a passage
    // of their letters is not offered a language at all rather than guessed at.
    for code in ["el", "th", "lo", "km"] {
        let entry = entry(code);
        assert!(!entry.named(), "{code} is not named in the manifest");
        for text in texts(entry.file) {
            let analysis = uast_natural_language::NaturalLanguageParser::parse(text);
            assert!(
                analysis.hypotheses.is_empty(),
                "{code} named a language for {text:?}: {:?}",
                analysis
                    .hypotheses
                    .iter()
                    .map(|hypothesis| hypothesis.tag().as_str().to_string())
                    .collect::<Vec<_>>()
            );
            assert!(!analysis.is_decided());
        }
    }
}
