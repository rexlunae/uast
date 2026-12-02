use uast_core::{Inflection, LanguageTag, Lexeme, UPos};
use uast_natural_language::{
    Catalog, Chunker, JapaneseMorphology, LanguageProfile, NaturalLanguageParser, SentenceAnalysis,
    Translator, translation,
};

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
        ("de", "en", "Das Haus ist groß.", "The house is big."),
        (
            "de",
            "en",
            "Der Hund sieht den Mann.",
            "The dog sees the man.",
        ),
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

#[test]
fn sentence_readers_reject_a_second_sentence_but_allow_trailing_whitespace() {
    let english = tag("en");
    let catalog = Catalog::seed_english();
    let profile = LanguageProfile::english();
    let chunker = Chunker::new(&catalog, &profile);
    for source in [
        "The house is big. The house is big.",
        "The house is big.\n\nThe house is big.",
    ] {
        assert!(chunker.analyse(source, &english).is_err(), "{source:?}");
        assert!(
            SentenceAnalysis::read(source, &english).is_err(),
            "{source:?}"
        );
        assert!(
            translation::translate_sentence(source, &english, &tag("es"), &[]).is_none(),
            "{source:?}"
        );
    }
    let source = "The house is big. \n\t";
    assert!(chunker.analyse(source, &english).is_ok());
    assert!(SentenceAnalysis::read(source, &english).is_ok());

    let catalog = Catalog::seed_japanese();
    let profile = LanguageProfile::japanese();
    let morphology = JapaneseMorphology::new(&catalog, &profile.case_marking);
    let chunker = Chunker::new(&catalog, &profile);
    assert!(
        chunker
            .analyse_with("富士山は活火山だ。 \n", &tag("ja"), &morphology)
            .is_ok()
    );
    assert!(
        chunker
            .analyse_with(
                "富士山は活火山だ。富士山は活火山だ。",
                &tag("ja"),
                &morphology
            )
            .is_err()
    );
}

#[test]
fn a_missing_target_tense_is_not_replaced_by_the_present() {
    let english = tag("en");
    let german = tag("de");
    let words = vec![("see".to_string(), "sehen".to_string())];
    let sentence = SentenceAnalysis::read("saw", &english).expect("a seeded past form");
    let error = sentence
        .realize(&english, &german, &words)
        .expect_err("the German seed has no past form");
    assert!(error.to_string().contains("Tense=Past"), "{error}");
    assert!(translation::translate_sentence("saw", &english, &german, &words).is_none());
    assert_eq!(
        translation::translate_sentence(
            "is",
            &english,
            &german,
            &[("be".to_string(), "sein".to_string())],
        )
        .as_deref(),
        Some("Ist")
    );

    let recorded = Translator::new()
        .in_profile(&english, LanguageProfile::english())
        .in_profile(&german, LanguageProfile::german())
        .with_lexicon(&Catalog::seed_german())
        .say(&english, &german, "see", "sehen")
        .translate_recorded(&sentence.analysis, &english, &german)
        .expect("low-level callers can still inspect deliberate losses");
    assert!(
        recorded
            .losses
            .iter()
            .any(|loss| loss.feature.as_str() == "Tense")
    );
}

#[test]
fn seeded_homographs_remain_ambiguous_until_context_identifies_a_language() {
    assert_eq!(translation::detected_language("me"), None);
    assert_eq!(translation::detected_language("me saw"), Some(tag("en")));
    assert_eq!(translation::detected_language("me perro"), Some(tag("es")));
}

#[test]
fn homograph_votes_do_not_depend_on_catalog_order_or_duplicate_entries() {
    let mut catalog = Catalog::seed_english();
    let spanish = Catalog::seed_spanish();
    catalog.languages.extend(spanish.languages);
    catalog.lexicon.extend(spanish.lexicon);
    catalog.lexicon.extend(Catalog::seed_english().lexicon);
    for _ in 0..2 {
        let analysis = NaturalLanguageParser::parse_with(&catalog, "me");
        assert!(!analysis.is_decided());
        assert_eq!(analysis.hypotheses.len(), 2);
        assert!(
            analysis
                .hypotheses
                .iter()
                .all(|hypothesis| hypothesis.lexicon_matches == 1)
        );
        let contextual = NaturalLanguageParser::parse_with(&catalog, "me perro");
        assert!(contextual.is_decided());
        assert_eq!(contextual.best().unwrap().tag(), &tag("es"));
        assert_eq!(
            contextual.words[0].lexeme.as_ref().unwrap().language,
            tag("es")
        );
        catalog.lexicon.reverse();
        catalog.languages.reverse();
    }
}

#[test]
fn target_nouns_and_agreement_choose_grammatical_gender_not_source_noun_classes() {
    assert_eq!(
        translation::translate_sentence(
            "Дом.",
            &tag("ru"),
            &tag("es"),
            &[("дом".to_string(), "casa".to_string())],
        )
        .as_deref(),
        Some("Casa.")
    );
    let words = [
        ("el", "der"),
        ("casa", "Haus"),
        ("ser", "sein"),
        ("grande", "groß"),
    ]
    .map(|(source, target)| (source.to_string(), target.to_string()));
    assert_eq!(
        translation::translate_sentence("La casa es grande.", &tag("es"), &tag("de"), &words)
            .as_deref(),
        Some("Das Haus ist groß.")
    );
}

#[test]
fn unsupported_object_fronting_is_refused_instead_of_reversing_german_roles() {
    let (_, _, pairs) = translation::BUILTIN_PHRASES
        .iter()
        .find(|(source, target, _)| *source == "de" && *target == "en")
        .unwrap();
    let words: Vec<_> = pairs
        .iter()
        .map(|(source, target)| (source.to_string(), target.to_string()))
        .collect();
    assert_eq!(
        translation::translate_sentence(
            "Der Mann sieht den Hund.",
            &tag("de"),
            &tag("en"),
            &words,
        )
        .as_deref(),
        Some("The man sees the dog.")
    );
    let source = "Den Hund sieht der Mann.";
    let error = SentenceAnalysis::read(source, &tag("de"))
        .expect_err("the positional reader cannot read a fronted object yet");
    assert!(
        error.to_string().contains("no subject-case reading"),
        "{error}"
    );
    assert!(translation::translate_sentence(source, &tag("de"), &tag("en"), &words).is_none());
    assert!(
        SentenceAnalysis::read("Der Hund sieht der Mann.", &tag("de")).is_err(),
        "a second nominative is not an accusative object"
    );
}

#[test]
fn an_unseeded_nouns_number_requires_explicit_target_lexical_data() {
    let sentence = SentenceAnalysis::read("flor", &tag("es")).expect("a seeded Spanish noun");
    let words = vec![("flor".to_string(), "flower".to_string())];
    assert!(sentence.realize(&tag("es"), &tag("en"), &words).is_err());
    let mut target = Catalog::seed_english();
    target.lexicon.push(Lexeme {
        headword: "flower".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        inflections: vec![Inflection {
            form: "flower".to_string(),
            features: vec!["Number=Sing".parse().unwrap()],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    assert_eq!(
        sentence
            .realize_with_catalog(&target, &tag("es"), &tag("en"), &words)
            .as_deref(),
        Ok("Flower")
    );
}

#[test]
fn german_syncretic_articles_admit_subject_and_object_slots() {
    let (_, _, pairs) = translation::BUILTIN_PHRASES
        .iter()
        .find(|(source, target, _)| *source == "de" && *target == "en")
        .unwrap();
    let words: Vec<_> = pairs
        .iter()
        .map(|(source, target)| (source.to_string(), target.to_string()))
        .collect();
    for (source, expected, case) in [
        ("Das Haus ist groß.", "The house is big.", "Case=Nom"),
        (
            "Der Mann sieht das Haus.",
            "The man sees the house.",
            "Case=Acc",
        ),
    ] {
        let sentence = SentenceAnalysis::read(source, &tag("de")).expect(source);
        assert_eq!(
            sentence.realize(&tag("de"), &tag("en"), &words).as_deref(),
            Ok(expected)
        );
        let article = sentence
            .analysis
            .words
            .iter()
            .find(|word| word.form.eq_ignore_ascii_case("das"))
            .unwrap();
        assert!(
            article.features.contains(&case.parse().unwrap()),
            "{article:?}"
        );
    }
    for source in [
        "Der Hund sieht der Mann.",
        "Den Hund sieht der Mann.",
        "Das Haus sieht der Mann.",
        "Der Mann sieht das Hund.",
    ] {
        assert!(
            SentenceAnalysis::read(source, &tag("de")).is_err(),
            "{source}"
        );
    }
}

#[test]
fn an_unrecorded_english_lemma_does_not_assert_singular_number() {
    let words = [
        ("el", "the"),
        ("casa", "premises"),
        ("ser", "be"),
        ("grande", "big"),
    ]
    .map(|(source, target)| (source.to_string(), target.to_string()));
    let sentence = SentenceAnalysis::read("La casa es grande.", &tag("es")).unwrap();
    let error = sentence
        .realize(&tag("es"), &tag("en"), &words)
        .expect_err("no target number information was supplied");
    assert!(error.to_string().contains("Number=Sing"), "{error}");
    let mut target = Catalog::seed_english();
    target.lexicon.push(Lexeme {
        headword: "premises".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        inflections: vec![Inflection {
            form: "premises".to_string(),
            features: vec!["Number=Plur".parse().unwrap()],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    assert!(
        sentence
            .realize_with_catalog(&target, &tag("es"), &tag("en"), &words)
            .is_err(),
        "a recorded plural does not supply a singular"
    );
}
