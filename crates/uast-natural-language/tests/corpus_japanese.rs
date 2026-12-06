//! The corner cases of Japanese, as the corpus records them.
//!
//! Japanese is written without spaces, so the tree layer's tokens come from
//! ICU4X's dictionary and not from white space: 東京大学 is two words, the
//! small っ belongs to the syllable before it or starts one of its own
//! depending on where the dictionary puts the boundary, and the full-width
//! stop ends a sentence while a full-width space separates without breaking
//! the paragraph.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{read_and_check, sentences, tokens};

/// The token texts of `source`, read as Japanese.
fn tokens_of(source: &str) -> Vec<String> {
    let tree = read_and_check("ja", source);
    tokens(&tree, source)
}

/// The sentence texts of `source`, read as Japanese.
fn sentences_of(source: &str) -> Vec<String> {
    let tree = read_and_check("ja", source);
    sentences(&tree, source)
}

#[test]
fn the_dictionary_draws_the_boundaries_between_words() {
    // No white space, and three words: a proper name cut in two, a particle,
    // and a verb with its inflection.
    assert_eq!(
        tokens_of("東京大学に行きました。"),
        ["東京", "大学", "に", "行き", "まし", "た", "。"]
    );
    assert_eq!(
        tokens_of("私は学生です。"),
        ["私", "は", "学生", "です", "。"]
    );
}

#[test]
fn a_full_width_stop_and_a_full_width_question_mark_end_a_sentence() {
    assert_eq!(sentences_of("元気ですか？"), ["元気ですか？"]);
    assert_eq!(
        sentences_of("「こんにちは」と彼は言った。そうですね！"),
        ["「こんにちは」と彼は言った。", "そうですね！"]
    );
    // The brackets of a quotation are tokens of their own, and the closing
    // one does not end the sentence it closes: the と after it does not either.
    assert_eq!(tokens_of("「こんにちは」"), ["「", "こんにちは", "」"]);
    assert_eq!(
        tokens_of("『吾輩は猫である』"),
        ["『", "吾輩", "は", "猫", "で", "ある", "』"]
    );
}

#[test]
fn katakana_and_latin_letters_mixed_into_japanese_text_keep_their_boundaries() {
    // The prolonged sound mark is part of the word it follows.
    assert_eq!(
        tokens_of("コーヒーをください。"),
        ["コーヒー", "を", "くだ", "さい", "。"]
    );
    assert_eq!(tokens_of("コーヒー"), ["コーヒー"]);
    // Latin letters and digits inside a Japanese sentence are a token of their
    // own, and the script change is the boundary.
    let tokens = tokens_of("OSはWindowsです。");
    assert!(tokens.contains(&"OS".to_string()), "{tokens:?}");
    assert!(tokens.contains(&"Windows".to_string()), "{tokens:?}");
    // Full-width digits are one run, and the Han character after the run is a
    // token of its own.
    let tokens = tokens_of("２０２４年５月１日です。");
    assert_eq!(tokens[0], "２０２４");
    assert!(tokens.contains(&"年".to_string()), "{tokens:?}");
    assert_eq!(tokens.last().map(String::as_str), Some("。"));
}

#[test]
fn a_small_kana_belongs_to_the_syllable_it_opens() {
    // きっさ is cut as き + っさ: the small っ opens the syllable っさ, and the
    // dictionary's boundary falls before it rather than after.
    assert_eq!(tokens_of("きっさ"), ["き", "っさ"]);
    assert_eq!(tokens_of("コーヒー"), ["コーヒー"]);
}

#[test]
fn a_full_width_space_separates_without_breaking_the_paragraph_and_a_newline_does_not_either() {
    // U+3000 is white space, and it is a token between the words it separates.
    assert_eq!(
        tokens_of("私　は　学生　です。"),
        ["私", "　", "は", "　", "学生", "　", "です", "。"]
    );
    // The white space at the end of a text is the discourse's, not the
    // sentence's.
    let tree = read_and_check("ja", "東京は晴れ。\n");
    assert_eq!(sentences(&tree, "東京は晴れ。\n"), ["東京は晴れ。"]);
    assert!(
        tokens(&tree, "東京は晴れ。\n")
            .last()
            .is_some_and(|token| token == "\n")
    );
}
