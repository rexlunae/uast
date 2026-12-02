#![cfg(feature = "natural-language")]

use uast_grammar::{LanguageTag, SentenceAnalysis, translation};

#[test]
fn sentence_translation_is_available_through_the_facade() {
    let ru: LanguageTag = "ru".parse().unwrap();
    let source = "Общество с ограниченной ответственностью «ИБС Экспертиза»";
    assert_eq!(translation::detected_language(source), Some(ru.clone()));
    let sentence = SentenceAnalysis::read(source, &ru).unwrap();
    assert_eq!(
        sentence.realize(&ru, &"en".parse().unwrap(), &[]).unwrap(),
        "Company with limited liability «IBS Expertise»",
    );
}

#[cfg(feature = "apertium")]
#[test]
fn optional_engine_errors_are_available_without_a_runtime() {
    let missing = std::env::temp_dir()
        .join(format!("uast-missing-apertium-{}", std::process::id()))
        .join("apertium");
    assert!(uast_grammar::Apertium::with_program(missing).is_err());
}
