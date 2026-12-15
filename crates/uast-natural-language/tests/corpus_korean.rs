//! The corner cases of Korean, as the corpus records them.
//!
//! Korean is written with spaces between phrases and no case, in Hangul, whose
//! syllables are composed of jamo. Its corners for this layer are the josa
//! written against the noun -- which the tree keeps inside the noun's token
//! because nothing in the text says where the noun ends -- a syllable that is a
//! particle in one word and part of another (가 in 아이가 and in 가방), and the
//! full-width punctuation Korean takes from Chinese in parallel with the Latin
//! one.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{read_and_check, sentences, tokens};

/// The token texts of `source`, read as Korean.
fn tokens_of(source: &str) -> Vec<String> {
    let tree = read_and_check("ko", source);
    tokens(&tree, source)
}

/// The sentence texts of `source`, read as Korean.
fn sentences_of(source: &str) -> Vec<String> {
    let tree = read_and_check("ko", source);
    sentences(&tree, source)
}

#[test]
fn a_josa_is_one_token_with_its_noun_because_the_text_does_not_say_where_one_ends() {
    // 아이가 is the noun and its subject particle, written as one token: a
    // syllable the segmenter keeps with the word before it is not a boundary.
    assert_eq!(
        tokens_of("아이가 책을 읽는다."),
        ["아이가", " ", "책을", " ", "읽는다", "."]
    );
    // The same syllable in a word that is not a noun and a particle is part of
    // the word: 가방 is *bag*, and no reader may split 가 from it.
    assert_eq!(
        tokens_of("가방이 무겁습니다."),
        ["가방이", " ", "무겁습니다", "."]
    );
}

#[test]
fn a_hangul_syllable_is_one_character_and_a_word_is_one_token() {
    // 나는 is 나 + 는, and the word boundary is after the syllable, not after
    // its jamo.
    assert_eq!(tokens_of("나는"), ["나는"]);
    let tokens = tokens_of("나는 학생입니다.");
    assert_eq!(tokens, ["나는", " ", "학생입니다", "."]);
}

#[test]
fn the_full_width_marks_korean_takes_from_chinese_end_a_sentence_as_the_latin_ones_do() {
    assert_eq!(sentences_of("맞아요！"), ["맞아요！"]);
    assert_eq!(sentences_of("한국어를 배웁니다。"), ["한국어를 배웁니다。"]);
    assert_eq!(
        sentences_of("나는 학생입니다. 당신은요?"),
        ["나는 학생입니다.", "당신은요?"]
    );
    // A quotation written with Korean's own brackets stays one sentence, and
    // the bracket is a token of its own.
    let tokens = tokens_of("「안녕하세요」라고 그가 말했다.");
    assert_eq!(tokens[0], "「");
    assert_eq!(tokens[2], "」");
}

#[test]
fn a_number_and_a_counter_are_tokens_of_their_own() {
    assert_eq!(
        tokens_of("책 세 권을 샀습니다."),
        ["책", " ", "세", " ", "권을", " ", "샀습니다", "."]
    );
}

#[test]
fn hangul_alone_names_korean_and_hangul_with_kana_does_not() {
    let analysis = uast_natural_language::NaturalLanguageParser::parse("가방");
    assert_eq!(
        analysis
            .best()
            .map(|hypothesis| hypothesis.tag().as_str().to_string()),
        Some("ko".to_string())
    );
    // A passage that mixes Hangul and kana is a passage of two scripts, and
    // each language that claims one of them scores by the characters it
    // claims. With two Hangul syllables against one kana, Korean leads by
    // enough to decide; with two against two -- 가방の本 -- the two are within
    // the contest margin and the analysis reports both rather than choosing.
    let analysis = uast_natural_language::NaturalLanguageParser::parse("가방の本");
    assert!(
        !analysis.is_decided(),
        "{:?}",
        analysis
            .hypotheses
            .iter()
            .map(|hypothesis| (
                hypothesis.tag().as_str().to_string(),
                hypothesis.confidence_ppm
            ))
            .collect::<Vec<_>>()
    );
    let tags: Vec<&str> = analysis
        .hypotheses
        .iter()
        .map(|hypothesis| hypothesis.tag().as_str())
        .collect();
    assert_eq!(tags, ["ko", "ja"], "the two scripts, best first");
    // With no evidence for either script outweighing the other, the two are
    // equal and the earlier tag leads without a finding.
    let analysis = uast_natural_language::NaturalLanguageParser::parse("가の");
    assert!(!analysis.is_decided());
    assert_eq!(
        analysis.hypotheses[0].confidence_ppm,
        analysis.hypotheses[1].confidence_ppm
    );
}
