//! The corner cases of Mandarin Chinese, as the corpus records them.
//!
//! Chinese is written without spaces, with no case, and its full-width
//! punctuation is what tells a sentence from a phrase: 。 ！ ？ ： ， “ ” all take
//! the width of a character and none is a Latin mark. Its corners are the
//! measure word between a number and its noun (一本), a date written with a
//! unit after each number, and the fact that a quotation's marks are its own.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{read_and_check, sentences, tokens};

/// The token texts of `source`, read as Chinese.
fn tokens_of(source: &str) -> Vec<String> {
    let tree = read_and_check("zh", source);
    tokens(&tree, source)
}

/// The sentence texts of `source`, read as Chinese.
fn sentences_of(source: &str) -> Vec<String> {
    let tree = read_and_check("zh", source);
    sentences(&tree, source)
}

#[test]
fn a_full_width_stop_ends_a_sentence_and_a_full_width_comma_does_not() {
    assert_eq!(sentences_of("我喜欢猫。"), ["我喜欢猫。"]);
    assert_eq!(
        sentences_of("今天很好，我很高兴。"),
        ["今天很好，我很高兴。"]
    );
    assert_eq!(sentences_of("你好吗？"), ["你好吗？"]);
    assert_eq!(sentences_of("太好了！"), ["太好了！"]);
    // The full-width colon and the quotation marks are tokens of their own,
    // and a quotation inside a sentence does not make two sentences.
    let source = "他说：“我来了。”";
    assert_eq!(sentences_of(source), [source]);
    assert_eq!(
        tokens_of(source),
        ["他", "说", "：", "“", "我来", "了", "。", "”"]
    );
}

#[test]
fn a_number_a_measure_word_and_a_date_each_keep_their_own_boundaries() {
    // The segmenter's dictionary reads 一本 as one word (the number and its
    // measure word written together) and 了一 as another (the aspect and the
    // verb): neither is a word the lexicon lists, and the tree holds each as
    // the token it is.
    assert_eq!(tokens_of("一本"), ["一本"]);
    assert_eq!(
        tokens_of("我买了一本书。"),
        ["我", "买", "了一", "本", "书", "。"]
    );
    // A date written with a unit after each number is read as the dictionary
    // reads it, run by run, and no unit is a word of its own in this layer.
    assert_eq!(
        tokens_of("二零二四年五月一日。"),
        ["二", "零", "二", "四年", "五月", "一日", "。"]
    );
    // A decimal point is the Latin one and stays inside its number.
    assert_eq!(
        tokens_of("价格是3.14元。"),
        ["价格", "是", "3.14", "元", "。"]
    );
}

#[test]
fn the_quotation_marks_and_title_marks_of_the_script_are_tokens_of_their_own() {
    let tokens = tokens_of("《红楼梦》很好看。");
    assert_eq!(tokens[0], "《");
    assert!(tokens.contains(&"红楼梦".to_string()), "{tokens:?}");
    assert!(tokens.contains(&"》".to_string()), "{tokens:?}");
}

#[test]
fn a_latin_word_inside_chinese_prose_is_a_token_apart_from_the_prose() {
    // The script change is the boundary, and the spaces around the Latin word
    // are tokens of the paragraph.
    let tokens = tokens_of("我用 USB 看电影。");
    assert!(tokens.contains(&"USB".to_string()), "{tokens:?}");
    assert!(tokens.contains(&" ".to_string()), "{tokens:?}");
}

#[test]
fn the_built_in_catalog_names_chinese_by_its_script_and_refuses_it_with_kana() {
    // Han with no kana is Chinese. Han with kana is Japanese, even where the
    // kana is one character of one particle.
    let analysis = uast_natural_language::NaturalLanguageParser::parse("我们今天去学校");
    assert_eq!(
        analysis
            .best()
            .map(|hypothesis| hypothesis.tag().as_str().to_string()),
        Some("zh".to_string())
    );
    assert!(analysis.is_decided());
    let analysis = uast_natural_language::NaturalLanguageParser::parse("我喜欢猫です。");
    assert_eq!(
        analysis
            .best()
            .map(|hypothesis| hypothesis.tag().as_str().to_string()),
        Some("ja".to_string()),
        "one kana makes it Japanese"
    );
    // The lexicon decides before the script does: the built-in catalog's one
    // Han headword is 猫, and it is recorded as Japanese, so a passage of it
    // alone is Japanese.
    let analysis = uast_natural_language::NaturalLanguageParser::parse("猫");
    assert_eq!(
        analysis
            .best()
            .map(|hypothesis| hypothesis.tag().as_str().to_string()),
        Some("ja".to_string())
    );
}
