use uast_core::LanguageTag;
use uast_natural_language::{Catalog, LanguageProfile, SentenceAnalysis, translation};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a language tag")
}

#[test]
fn a_sentence_is_read_once_and_lowered_to_several_targets() {
    let sentence = SentenceAnalysis::read(
        "Общество с ограниченной ответственностью «ИБС Экспертиза»!",
        &tag("ru-RU"),
    )
    .expect("a supported company form");
    sentence.analysis.check().expect("a valid dependency tree");
    assert_eq!(
        sentence.analysis.words[0].lemma.as_deref(),
        Some("limited_liability_company")
    );
    for (target, expected) in [
        ("en", "Company with limited liability «IBS Expertise»!"),
        (
            "es",
            "Sociedad de responsabilidad limitada «IBS Expertise»!",
        ),
        (
            "de",
            "Gesellschaft mit beschränkter Haftung «IBS Expertise»!",
        ),
        ("ja", "有限責任会社«IBS Expertise»!"),
        ("zh", "有限责任公司«IBS Expertise»!"),
        ("ko", "유한책임회사 «IBS Expertise»!"),
        ("id", "Perseroan terbatas «IBS Expertise»!"),
        ("sw", "Kampuni yenye dhima ndogo «IBS Expertise»!"),
        ("ar", "شركة ذات مسؤولية محدودة «IBS Expertise»!"),
    ] {
        assert_eq!(
            sentence
                .realize(&tag("ru"), &tag(target), &[])
                .expect(target),
            expected
        );
    }
}

#[test]
fn seed_translation_uses_lemmas_and_refuses_unsupported_prose() {
    let mappings = translation::BUILTIN_PHRASES
        .iter()
        .find(|(from, into, _)| *from == "en" && *into == "es")
        .expect("an English to Spanish demo");
    let words: Vec<_> = mappings
        .2
        .iter()
        .map(|(from, into)| (from.to_string(), into.to_string()))
        .collect();
    assert_eq!(
        translation::translate_sentence("The house is big.", &tag("en-US"), &tag("es"), &words),
        Some("La casa es grande.".to_string()),
    );
    assert!(SentenceAnalysis::read("С понедельника", &tag("ru")).is_err());
    assert!(
        translation::translate_sentence("С понедельника", &tag("ru"), &tag("en"), &[]).is_none()
    );
}

#[test]
fn seeded_discovery_preserves_builtin_decisions_and_recognizes_company_forms() {
    assert_eq!(
        translation::detected_language("The house is big."),
        Some(tag("en"))
    );
    assert_eq!(
        translation::detected_language("Общество с ограниченной ответственностью «ИБС Экспертиза»"),
        Some(tag("ru"))
    );
    assert_eq!(translation::detected_language("ыъэ"), None);
    assert_eq!(
        LanguageProfile::for_language(&tag("es-ES")),
        LanguageProfile::for_language(&tag("es"))
    );
    assert_eq!(
        Catalog::seed_for(&tag("ru-RU")),
        Some(Catalog::seed_russian())
    );
    assert!(Catalog::seed_for(&tag("fr")).is_none());
    assert_eq!(translation::detected_language("Haus"), Some(tag("de")));
    assert_eq!(translation::detected_language("qzxwv"), None);
    assert_eq!(translation::detected_language("Haus perro"), None);
    assert!(!translation::supports_pair(&tag("ru"), &tag("ru-RU")));
}

#[test]
fn demonstration_articles_are_realized_by_the_target_paradigm() {
    for (from, into, source, expected) in [
        ("en", "de", "The house is big.", "Das Haus ist groß."),
        ("es", "en", "La casa es grande.", "The house is big."),
    ] {
        let (_, _, pairs) = translation::BUILTIN_PHRASES
            .iter()
            .find(|(source, target, _)| *source == from && *target == into)
            .unwrap();
        let words: Vec<_> = pairs
            .iter()
            .map(|(from, into)| (from.to_string(), into.to_string()))
            .collect();
        assert_eq!(
            translation::translate_sentence(source, &tag(from), &tag(into), &words).as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn case_folded_mapping_keys_use_the_source_catalogs_canonical_lemma() {
    assert_eq!(
        translation::translate_sentence(
            "Haus",
            &tag("de"),
            &tag("en"),
            &[("haus".to_string(), "house".to_string())],
        )
        .as_deref(),
        Some("House"),
    );
}
