//! How often language detection names the right language.
//!
//! A labelled corpus in each language the built-in profile table claims to
//! support. The rate is the honest number: a detector that answers "und" or
//! the wrong tag on real prose has not earned the claim that the language is
//! supported, whatever its per-sentence components report.
//!
//! Two paths are measured because they share a catalog but not a caller.
//! `parse_detected_with(Catalog::builtin(), ..)` is what a reader of the tree
//! gets, and `translation::detected_language` is what a translator gets.
//!
//! Run with `--nocapture` to see each miss.

use uast_core::{LanguageBearing, SourceLanguage};
use uast_natural_language::{Catalog, DiscourseParser, translation};

const CORPUS: &[(&str, &str)] = &[
    ("en", "The cat is on the mat."),
    ("en", "The quick brown fox jumps over the lazy dog."),
    (
        "en",
        "This is a longer English sentence that describes a function returning the sum of two numbers.",
    ),
    ("en", "She walked to the shop and bought a loaf of bread."),
    (
        "en",
        "We should not forget that the meeting starts at ten in the morning.",
    ),
    ("es", "El gato está sobre la alfombra."),
    ("es", "La casa es grande y el jardín es pequeño."),
    ("es", "Quiero comprar un libro para mi hermana mañana."),
    ("de", "Die Katze sitzt auf der Matte."),
    ("de", "Das Haus ist groß und der Garten ist klein."),
    ("de", "Wir müssen heute noch einkaufen gehen."),
    ("ja", "猫はマットの上にいます。"),
    ("ja", "この本はとても面白いです。"),
    ("zh", "猫在垫子上。"),
    ("zh", "我昨天买了一本很有意思的书。"),
    ("ko", "고양이가 매트 위에 있습니다."),
    ("ko", "이 책은 아주 재미있습니다."),
    ("ru", "Кошка сидит на ковре."),
    ("ru", "Мы должны закончить работу сегодня вечером."),
    ("ar", "القطة على السجادة."),
    ("ar", "أريد شراء كتاب لأختي غدا."),
    ("id", "Kucing itu duduk di atas tikar."),
    ("id", "Saya ingin membeli sebuah buku besok."),
    ("sw", "Paka anakakaa juu ya mkeka."),
    ("sw", "Ninataka kununua kitabu kesho."),
];

/// The language `parse_detected_with` would read `text` in.
fn builtin_detection(text: &str) -> Option<String> {
    let tree = DiscourseParser::parse_detected_with(Catalog::builtin(), text).ok()?;
    let language = tree.source_language().ok().flatten()?;
    let SourceLanguage::Natural(name) = language else {
        return None;
    };
    Some(name.as_str().to_string())
}

fn score(name: &str, detect: fn(&str) -> Option<String>) {
    let mut correct = 0usize;
    let mut wrong: Vec<String> = vec![];
    for (expected, text) in CORPUS {
        let found = detect(text);
        if found.as_deref() == Some(*expected) {
            correct += 1;
        } else {
            wrong.push(format!("expected {expected}, found {found:?}: {text}"));
        }
    }
    println!("{name}: {correct}/{} correct", CORPUS.len());
    for line in &wrong {
        println!("  miss: {line}");
    }
    assert!(
        correct * 100 >= CORPUS.len() * 90,
        "{name}: {correct}/{} correct, below 90%:\n{}",
        CORPUS.len(),
        wrong.join("\n")
    );
}

#[test]
fn builtin_catalog_names_the_language_of_labelled_prose() {
    score("builtin catalog", builtin_detection);
}

#[test]
fn translation_path_names_the_language_of_labelled_prose() {
    score("translation path", |text| {
        translation::detected_language(text).map(|t| t.as_str().to_string())
    });
}

#[test]
fn a_word_only_one_catalog_language_writes_names_it() {
    // The lexicon is evidence, and one unambiguous function word is enough.
    // This is what keeps a Latin-script word from falling through to an
    // undifferentiated script tie.
    for word in ["the", "with", "on", "and"] {
        assert_eq!(
            builtin_detection(word),
            Some("en".to_string()),
            "{word:?} is written by English and only English here"
        );
    }
    assert_eq!(
        builtin_detection("The cat is on the mat."),
        Some("en".to_string())
    );
}

#[test]
fn a_single_letter_shared_across_languages_does_not_claim_one() {
    // Polish *i* is English's pronoun and Polish's *and*, and one letter is
    // not evidence. A one-letter Latin word must not let Polish prose be read
    // as English over a statistical model that read the sentence correctly.
    let text =
        "Polscy podróżnicy wędrowali przez góry i odpoczywali nad rzeką, zanim ruszyli dalej.";
    let analysis = uast_natural_language::NaturalLanguageParser::parse(text);
    assert_ne!(
        analysis.best().map(|h| h.tag().as_str().to_string()),
        Some("en".to_string()),
        "Polish prose is not English"
    );
}

#[test]
fn a_word_two_languages_write_is_undecided_rather_than_guessed() {
    // `an` is an English article and a German preposition. One word is not
    // evidence to choose between them, and the ranking says so instead of
    // picking by tag order.
    let analysis = uast_natural_language::NaturalLanguageParser::parse("an");
    assert!(
        !analysis.is_decided(),
        "`an` is shared, so it is not decided"
    );
    let leaders: Vec<&str> = analysis
        .hypotheses
        .iter()
        .take(2)
        .map(|h| h.tag().as_str())
        .collect();
    assert_eq!(leaders.len(), 2);
    assert!(
        leaders.contains(&"en") && leaders.contains(&"de"),
        "both claimants lead: {leaders:?}"
    );
}

#[test]
fn a_short_chinese_sentence_is_chinese() {
    // 猫 is written by both Chinese and Japanese, but 在 and 垫子 are Chinese,
    // so the evidence names Chinese and the result is decided.
    assert_eq!(builtin_detection("猫在垫子上。"), Some("zh".to_string()));
    let analysis = uast_natural_language::NaturalLanguageParser::parse("猫在垫子上。");
    assert!(analysis.is_decided(), "the Chinese evidence decides it");
    assert_eq!(
        analysis.best().map(|h| h.tag().as_str().to_string()),
        Some("zh".to_string())
    );
}
