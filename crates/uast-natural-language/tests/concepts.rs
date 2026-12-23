//! Concept-mediated semantic translation: source analysis attaches
//! language-neutral [`ConceptId`]s once without knowing any destination
//! language, and any target lowers those concepts through its own lexicon and
//! profile (`O(N)` per language instead of `O(N^2)` pairwise tables).

use uast_core::{
    Agreement, ConceptId, DependencyAnalysis, FeatureName, Inflection, LanguageTag, Lexeme,
    Linearization, Rule, Side, UPos, UniversalRelation,
};
use uast_natural_language::{
    CaseMarking, Catalog, ClauseOrder, LanguageProfile, LanguageResources, NullSubject,
    NumberFormat, Orthography, Predicate, Realizer, SentenceAnalysis, Translator, translation,
};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a language tag")
}

fn lexeme(
    language: &str,
    upos: UPos,
    headword: &str,
    forms: &[(&str, &[&str])],
    concepts: &[&str],
) -> Lexeme {
    Lexeme {
        headword: headword.to_string(),
        language: tag(language),
        upos: Some(upos),
        concepts: concepts
            .iter()
            .map(|id| id.parse().expect("a concept id"))
            .collect(),
        inflections: forms
            .iter()
            .map(|(form, features)| Inflection {
                form: form.to_string(),
                features: features
                    .iter()
                    .map(|feature| feature.parse().expect("a UD feature"))
                    .collect(),
                dialect: None,
            })
            .collect(),
        ..Lexeme::default()
    }
}

fn french_profile() -> LanguageProfile {
    let mut rules = vec![
        Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
        Rule::after(UniversalRelation::Amod, 1),
    ];
    rules.extend(LanguageProfile::english().order.rules);
    LanguageProfile {
        order: Linearization::new(rules, Side::After),
        agreement: Agreement::new(
            &[FeatureName::GENDER, FeatureName::NUMBER],
            &[UniversalRelation::Det, UniversalRelation::Amod],
        )
        .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
        suffixes: Vec::new(),
        fusions: Vec::new(),
        relatives: vec!["que".to_string(), "qui".to_string()],
        case: Vec::new(),
        null_subject: NullSubject::when(&["Mood=Imp"]),
        clause_order: ClauseOrder::SubjectFirst,
        case_marking: CaseMarking::None,
        orthography: Orthography::spaced(),
        numbers: NumberFormat::spanish(),
        inflects: ["Number", "Gender", "Tense", "Mood", "Person"]
            .into_iter()
            .map(|name| name.parse().expect("a UD feature name"))
            .collect(),
        predicate: Predicate::Verbal,
        ..LanguageProfile::spanish()
    }
}

fn french_catalog() -> Catalog {
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            lexeme(
                "fr",
                UPos::Det,
                "le",
                &[
                    ("le", &["Gender=Masc", "Number=Sing"]),
                    ("la", &["Gender=Fem", "Number=Sing"]),
                    ("les", &["Gender=Masc", "Number=Plur"]),
                    ("les", &["Gender=Fem", "Number=Plur"]),
                ],
                &[ConceptId::DEFINITE_ARTICLE.as_str()],
            ),
            lexeme(
                "fr",
                UPos::Noun,
                "maison",
                &[
                    ("maison", &["Gender=Fem", "Number=Sing"]),
                    ("maisons", &["Gender=Fem", "Number=Plur"]),
                ],
                &["uast:house"],
            ),
            lexeme(
                "fr",
                UPos::Aux,
                "être",
                &[
                    ("est", &["Number=Sing", "Person=3", "Tense=Pres"]),
                    ("sont", &["Number=Plur", "Person=3", "Tense=Pres"]),
                ],
                &[ConceptId::COPULA.as_str()],
            ),
            lexeme(
                "fr",
                UPos::Adj,
                "grand",
                &[
                    ("grand", &["Gender=Masc", "Number=Sing"]),
                    ("grande", &["Gender=Fem", "Number=Sing"]),
                    ("grands", &["Gender=Masc", "Number=Plur"]),
                    ("grandes", &["Gender=Fem", "Number=Plur"]),
                ],
                &["uast:big"],
            ),
        ],
    }
    .with_languages()
}

#[test]
fn source_analysis_attaches_concepts_without_a_target_language() {
    let english = SentenceAnalysis::read("The house is big.", &tag("en")).expect("reads English");
    let concepts: Vec<Option<&str>> = english
        .analysis
        .words
        .iter()
        .map(|word| word.concept.as_ref().map(ConceptId::as_str))
        .collect();
    assert_eq!(
        concepts,
        vec![
            Some("uast:definite_article"),
            Some("uast:house"),
            Some("uast:copula"),
            Some("uast:big"),
            None,
        ]
    );
}

#[test]
fn one_analysis_lowers_to_multiple_targets_without_pairwise_phrases() {
    let english = tag("en");
    let spanish = tag("es");
    let german = tag("de");

    let from_en = SentenceAnalysis::read("The house is big.", &english).expect("reads English");
    assert_eq!(
        from_en
            .realize(&english, &spanish, &[])
            .expect("to Spanish"),
        "La casa es grande."
    );
    assert_eq!(
        from_en.realize(&english, &german, &[]).expect("to German"),
        "Das Haus ist groß."
    );

    let from_es = SentenceAnalysis::read("La casa es grande.", &spanish).expect("reads Spanish");
    assert_eq!(
        from_es
            .realize(&spanish, &english, &[])
            .expect("to English"),
        "The house is big."
    );
    assert_eq!(
        from_es.realize(&spanish, &german, &[]).expect("to German"),
        "Das Haus ist groß."
    );

    let from_de =
        SentenceAnalysis::read("Der Hund sieht den Mann.", &german).expect("reads German");
    assert_eq!(
        from_de.realize(&german, &english, &[]).expect("to English"),
        "The dog sees the man."
    );

    let from_ja = SentenceAnalysis::read("大きい家", &tag("ja")).expect("reads Japanese fragment");
    assert_eq!(
        from_ja
            .realize(&tag("ja"), &english, &[])
            .expect("to English"),
        "Big house"
    );
    assert_eq!(
        from_ja
            .realize(&tag("ja"), &spanish, &[])
            .expect("to Spanish"),
        "Casa grande"
    );
}

#[test]
fn one_russian_analysis_lowers_to_all_nine_other_seeded_languages_via_concepts() {
    let russian = tag("ru");
    let analysis = SentenceAnalysis::read("Дом.", &russian).expect("reads Russian");
    assert_eq!(
        analysis.analysis.words[0]
            .concept
            .as_ref()
            .map(ConceptId::as_str),
        Some("uast:house")
    );
    for (target, expected) in [
        ("en", "House."),
        ("es", "Casa."),
        ("de", "Haus."),
        ("ja", "家."),
        ("zh", "房子."),
        ("ko", "집."),
        ("id", "Rumah."),
        ("sw", "Nyumba."),
        ("ar", "بيت."),
    ] {
        assert_eq!(
            analysis
                .realize(&russian, &tag(target), &[])
                .unwrap_or_else(|error| panic!("{target}: {error}")),
            expected
        );
    }
}

#[test]
fn adding_a_new_language_works_across_existing_languages_with_zero_pairwise_tables() {
    let fr = tag("fr");
    let fr_catalog = french_catalog();
    let fr_profile = french_profile();
    let fr_resources = LanguageResources {
        language: &fr,
        catalog: &fr_catalog,
        profile: &fr_profile,
    };

    let analysis = SentenceAnalysis::read_with_language_data("La maison est grande.", fr_resources)
        .expect("reads French");
    for (target_code, expected) in [
        ("en", "The house is big."),
        ("es", "La casa es grande."),
        ("de", "Das Haus ist groß."),
    ] {
        let target_tag = tag(target_code);
        let target_catalog = Catalog::seed_for(&target_tag).expect("seed catalog");
        let target_profile = LanguageProfile::for_language(&target_tag).expect("profile");
        let realized = analysis
            .realize_with_language_data(
                fr_resources,
                LanguageResources {
                    language: &target_tag,
                    catalog: &target_catalog,
                    profile: &target_profile,
                },
                &[],
            )
            .unwrap_or_else(|error| panic!("fr -> {target_code}: {error}"));
        assert_eq!(realized, expected);
    }

    let en = tag("en");
    let en_catalog = Catalog::seed_english();
    let en_profile = LanguageProfile::english();
    let from_en = SentenceAnalysis::read("The house is big.", &en).expect("reads English");
    let to_fr = from_en
        .realize_with_language_data(
            LanguageResources {
                language: &en,
                catalog: &en_catalog,
                profile: &en_profile,
            },
            fr_resources,
            &[],
        )
        .expect("en -> fr via shared concepts");
    assert_eq!(to_fr, "La maison est grande.");
}

#[test]
fn polysemous_lexemes_do_not_guess_a_concept() {
    let en = tag("en");
    let es = tag("es");
    let source_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![lexeme(
            "en",
            UPos::Noun,
            "bank",
            &[("bank", &["Number=Sing"])],
            &["uast:river_bank", "uast:financial_bank"],
        )],
    };
    let target_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![
            lexeme(
                "es",
                UPos::Noun,
                "orilla",
                &[("orilla", &["Gender=Fem", "Number=Sing"])],
                &["uast:river_bank"],
            ),
            lexeme(
                "es",
                UPos::Noun,
                "banco",
                &[("banco", &["Gender=Masc", "Number=Sing"])],
                &["uast:financial_bank"],
            ),
        ],
    };
    let source = LanguageResources {
        language: &en,
        catalog: &source_catalog,
        profile: &LanguageProfile::english(),
    };
    let target = LanguageResources {
        language: &es,
        catalog: &target_catalog,
        profile: &LanguageProfile::spanish(),
    };
    let analysis = SentenceAnalysis::read_with_language_data("bank", source).expect("reads word");
    assert_eq!(
        analysis.analysis.words[0].concept, None,
        "polysemy stays explicit"
    );
    assert!(
        analysis
            .realize_with_language_data(source, target, &[])
            .is_err(),
        "ambiguous word must not silently choose one sense"
    );
}

#[test]
fn concepts_survive_chained_hops_and_rank_by_writability_and_frequency() {
    let en = tag("en");
    let es = tag("es");
    let de = tag("de");

    let source = SentenceAnalysis::read("The house is big.", &en).expect("reads English");
    let spanish_catalog = Catalog::seed_spanish();
    let german_catalog = Catalog::seed_german();

    let hop1 = Translator::new()
        .in_profile(&en, LanguageProfile::english())
        .in_profile(&es, LanguageProfile::spanish())
        .with_lexicon(&spanish_catalog)
        .translate(&source.analysis, &en, &es)
        .expect("en -> es via concepts");
    assert_eq!(
        hop1.words[1].concept.as_ref().map(ConceptId::as_str),
        Some("uast:house")
    );

    let hop2 = Translator::new()
        .in_profile(&es, LanguageProfile::spanish())
        .in_profile(&de, LanguageProfile::german())
        .with_lexicon(&german_catalog)
        .translate(&hop1, &es, &de)
        .expect("es -> de via concepts");
    let realized = Realizer::new(&german_catalog)
        .realize(&hop2, &de, &LanguageProfile::german())
        .expect("realizes German");
    assert_eq!(realized.text, "Das Haus ist groß.");

    // Frequency ranking among multiple target lexemes for one concept.
    let mut rare = lexeme(
        "en",
        UPos::Noun,
        "premises",
        &[("premises", &["Number=Sing"])],
        &["uast:house"],
    );
    rare.frequency = 2;
    let mut common = lexeme(
        "en",
        UPos::Noun,
        "house",
        &[("house", &["Number=Sing"])],
        &["uast:house"],
    );
    common.frequency = 400;
    let catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![rare, common],
    };
    let mut casa =
        DependencyAnalysis::from_conllu("1\tcasa\tcasa\tNOUN\t_\tNumber=Sing\t0\troot\t_\t_\n")
            .expect("analysis");
    casa.words[0].concept = Some("uast:house".parse().unwrap());
    let translated = Translator::new()
        .in_profile(&es, LanguageProfile::spanish())
        .in_profile(&en, LanguageProfile::english())
        .with_lexicon(&catalog)
        .translate(&casa, &es, &en)
        .expect("es -> en");
    assert_eq!(translated.words[0].lemma.as_deref(), Some("house"));
}

#[test]
fn company_designation_records_shared_concepts_and_missing_categories_still_fail() {
    let ru = tag("ru");
    let company = SentenceAnalysis::read(
        "Общество с ограниченной ответственностью «ИБС Экспертиза»",
        &ru,
    )
    .expect("reads company");
    assert_eq!(
        company.analysis.words[0].concept,
        Some(ConceptId::LIMITED_LIABILITY_COMPANY)
    );
    assert_eq!(
        company.analysis.words[1].concept,
        Some(ConceptId::COMPANY_NAME)
    );

    // Japanese has no definite article and plain i-adjectives take no copula
    // `だ`: English "The house is big." lowers cleanly to `家が大きい。` without
    // mapping `the` to a topic particle or attaching `だ`.
    assert_eq!(
        translation::translate_sentence("The house is big.", &tag("en"), &tag("ja"), &[])
            .as_deref(),
        Some("家が大きい。")
    );
    // German seed has no participle for `sehen`: `seeing` must still fail.
    assert!(translation::translate_sentence("seeing", &tag("en"), &tag("de"), &[]).is_none());
    // Distinct profiled pairs are supported via the shared concept layer; same
    // base language is not.
    assert!(translation::supports_pair(&tag("es"), &tag("de")));
    assert!(!translation::supports_pair(&tag("en"), &tag("en-US")));
}

#[test]
fn separate_polysemous_entries_stay_ambiguous_in_both_orders() {
    let en = tag("en");
    let es = tag("es");
    let en_profile = LanguageProfile::english();
    let es_profile = LanguageProfile::spanish();

    let river = lexeme(
        "en",
        UPos::Noun,
        "bank",
        &[("bank", &["Number=Sing"])],
        &["uast:bank_river"],
    );
    let finance = lexeme(
        "en",
        UPos::Noun,
        "bank",
        &[("bank", &["Number=Sing"])],
        &["uast:bank_financial"],
    );

    let mut es_catalog = Catalog::seed_spanish();
    es_catalog.lexicon.push(lexeme(
        "es",
        UPos::Noun,
        "orilla",
        &[("orilla", &["Gender=Fem", "Number=Sing"])],
        &["uast:bank_river"],
    ));
    es_catalog.lexicon.push(lexeme(
        "es",
        UPos::Noun,
        "banco",
        &[("banco", &["Gender=Masc", "Number=Sing"])],
        &["uast:bank_financial"],
    ));

    for entries in [
        vec![river.clone(), finance.clone()],
        vec![finance.clone(), river.clone()],
    ] {
        let mut en_catalog = Catalog::seed_english();
        en_catalog.lexicon.extend(entries);
        let en_resources = LanguageResources {
            language: &en,
            catalog: &en_catalog,
            profile: &en_profile,
        };
        let es_resources = LanguageResources {
            language: &es,
            catalog: &es_catalog,
            profile: &es_profile,
        };

        // Clause analysis must leave `bank`'s concept unset regardless of order.
        let clause = SentenceAnalysis::read_with_language_data("The bank is big.", en_resources)
            .expect("reads clause");
        assert_eq!(clause.analysis.words[1].concept, None);
        assert!(
            clause
                .realize_with_language_data(en_resources, es_resources, &[])
                .is_err(),
            "separate polysemous noun entries must not pick a sense by dictionary order"
        );

        // Single-word analysis must also leave `bank`'s concept unset.
        let single =
            SentenceAnalysis::read_with_language_data("bank", en_resources).expect("reads word");
        assert_eq!(single.analysis.words[0].concept, None);
        assert!(
            single
                .realize_with_language_data(en_resources, es_resources, &[])
                .is_err()
        );
    }

    // Morphological analysis (`Chunker::analyse_with`) must apply the same rule
    // across separate entries in both orders (e.g., homonymous Japanese nouns).
    let ja = tag("ja");
    let ja_profile = LanguageProfile::japanese();
    let bridge = lexeme("ja", UPos::Noun, "はし", &[("はし", &[])], &["uast:bridge"]);
    let chopsticks = lexeme(
        "ja",
        UPos::Noun,
        "はし",
        &[("はし", &[])],
        &["uast:chopsticks"],
    );
    for entries in [
        vec![bridge.clone(), chopsticks.clone()],
        vec![chopsticks.clone(), bridge.clone()],
    ] {
        let mut ja_catalog = Catalog::seed_japanese();
        ja_catalog.lexicon.extend(entries);
        let morph =
            uast_natural_language::JapaneseMorphology::new(&ja_catalog, &ja_profile.case_marking);
        let analysis = uast_natural_language::Chunker::new(&ja_catalog, &ja_profile)
            .analyse_with("はしは活火山だ。", &ja, &morph)
            .expect("reads Japanese clause");
        let noun = analysis
            .words
            .iter()
            .find(|w| w.lemma.as_deref() == Some("はし"))
            .expect("finds noun");
        assert_eq!(
            noun.concept, None,
            "morphological analysis must leave ambiguous separate entries unset"
        );
    }
}

#[test]
fn japanese_copula_refuses_adjectival_predicate_and_places_nominal_copula_after_head() {
    let es = tag("es");
    let ja = tag("ja");

    // Spanish "Es grande." has `ser` (`Cop`) on `grande` (`Adj`). Japanese plain
    // i-adjectives (`大きい`) do not take `だ`, so transfer drops the copula and
    // realizes `大きい。` rather than ungrammatical `だ大きい` or `大きいだ`.
    let adj_clause = SentenceAnalysis::read("Es grande.", &es).expect("reads Spanish");
    assert_eq!(
        adj_clause
            .realize(&es, &ja, &[])
            .expect("drops copula on Japanese i-adjective"),
        "大きい。"
    );

    // Nominal predicates in Japanese (`家だ`) place `だ` after the nominal head.
    let mut nominal = DependencyAnalysis::from_conllu(
        "1\t家\t家\tNOUN\t_\t_\t0\troot\t_\t_\n\
         2\tだ\tだ\tVERB\t_\tTense=Pres\t1\tcop\t_\t_\n",
    )
    .expect("nominal predicate tree");
    nominal.words[0].concept = Some("uast:house".parse().unwrap());
    nominal.words[1].concept = Some(ConceptId::COPULA);
    let realized = Realizer::new(&Catalog::seed_japanese())
        .realize(&nominal, &ja, &LanguageProfile::japanese())
        .expect("realizes Japanese nominal predicate");
    assert_eq!(realized.text, "家だ");
}

#[test]
fn target_homographs_realize_using_the_resolved_concepts_entry() {
    let en = tag("en");
    let es = tag("es");
    let en_profile = LanguageProfile::english();
    let es_profile = LanguageProfile::spanish();

    let mut en_catalog = Catalog::seed_english();
    en_catalog.lexicon.push(lexeme(
        "en",
        UPos::Noun,
        "capital",
        &[("capital", &["Number=Sing"])],
        &["uast:capital_city"],
    ));

    // Spanish lists masculine `capital` (financial assets) BEFORE feminine
    // `capital` (capital city). Both share lemma `capital` and `UPos::Noun`.
    let mut es_catalog = Catalog::seed_spanish();
    es_catalog.lexicon.push(lexeme(
        "es",
        UPos::Noun,
        "capital",
        &[("capital", &["Gender=Masc", "Number=Sing"])],
        &["uast:capital_finance"],
    ));
    es_catalog.lexicon.push(lexeme(
        "es",
        UPos::Noun,
        "capital",
        &[("capital", &["Gender=Fem", "Number=Sing"])],
        &["uast:capital_city"],
    ));

    let en_resources = LanguageResources {
        language: &en,
        catalog: &en_catalog,
        profile: &en_profile,
    };
    let es_resources = LanguageResources {
        language: &es,
        catalog: &es_catalog,
        profile: &es_profile,
    };

    let analysis = SentenceAnalysis::read_with_language_data("The capital is big.", en_resources)
        .expect("reads English");
    let spanish = analysis
        .realize_with_language_data(en_resources, es_resources, &[])
        .expect("realizes feminine Spanish capital");
    assert_eq!(spanish, "La capital es grande.");
}

#[test]
fn shared_polysemy_refuses_when_unrelated_same_pos_homograph_exists() {
    let en = tag("en");
    let es = tag("es");
    let en_profile = LanguageProfile::english();
    let es_profile = LanguageProfile::spanish();

    let mut en_catalog = Catalog::seed_english();
    en_catalog.lexicon.push(lexeme(
        "en",
        UPos::Noun,
        "capital",
        &[("capital", &["Number=Sing"])],
        &["uast:capital_city", "uast:capital_seat"],
    ));

    // Masculine `capital` (unrelated financial sense) is listed BEFORE feminine
    // `capital` (the exact two administrative senses). Because concept-free
    // target lookup would hit the first same-POS homograph, shared-polysemy
    // transfer must refuse rather than silently emitting masculine `El capital`.
    let mut es_catalog = Catalog::seed_spanish();
    es_catalog.lexicon.push(lexeme(
        "es",
        UPos::Noun,
        "capital",
        &[("capital", &["Gender=Masc", "Number=Sing"])],
        &["uast:capital_finance"],
    ));
    es_catalog.lexicon.push(lexeme(
        "es",
        UPos::Noun,
        "capital",
        &[("capital", &["Gender=Fem", "Number=Sing"])],
        &["uast:capital_city", "uast:capital_seat"],
    ));

    let en_resources = LanguageResources {
        language: &en,
        catalog: &en_catalog,
        profile: &en_profile,
    };
    let es_resources = LanguageResources {
        language: &es,
        catalog: &es_catalog,
        profile: &es_profile,
    };

    let analysis = SentenceAnalysis::read_with_language_data("The capital is big.", en_resources)
        .expect("reads English");
    assert!(
        analysis
            .realize_with_language_data(en_resources, es_resources, &[])
            .is_err(),
        "shared polysemy must refuse when an unrelated same-POS homograph shares the target lemma"
    );
}

#[test]
fn writable_synonym_outranks_higher_frequency_non_writable_synonym() {
    let es = tag("es");
    let fr = tag("fr");
    let es_profile = LanguageProfile::spanish();
    let fr_profile = french_profile();

    // Spanish plural feminine noun `casas`.
    let mut es_catalog = Catalog::seed_spanish();
    es_catalog.lexicon.push(lexeme(
        "es",
        UPos::Noun,
        "vivienda",
        &[
            ("vivienda", &["Gender=Fem", "Number=Sing"]),
            ("viviendas", &["Gender=Fem", "Number=Plur"]),
        ],
        &["uast:dwelling"],
    ));

    // French catalog has two masculine synonyms for `uast:dwelling`:
    // - `logement` is much more frequent (100) but only lists singular;
    // - `bâtiment` is less frequent (10) but lists both singular and plural.
    // Neither matches Spanish `Gender=Fem`, yet `bâtiment` satisfies the
    // required `Number=Plur` and must outrank `logement`.
    let mut fr_catalog = french_catalog();
    let mut common_sg_only = lexeme(
        "fr",
        UPos::Noun,
        "logement",
        &[("logement", &["Gender=Masc", "Number=Sing"])],
        &["uast:dwelling"],
    );
    common_sg_only.frequency = 100;
    let mut rarer_with_plur = lexeme(
        "fr",
        UPos::Noun,
        "bâtiment",
        &[
            ("bâtiment", &["Gender=Masc", "Number=Sing"]),
            ("bâtiments", &["Gender=Masc", "Number=Plur"]),
        ],
        &["uast:dwelling"],
    );
    rarer_with_plur.frequency = 10;
    fr_catalog.lexicon.push(common_sg_only);
    fr_catalog.lexicon.push(rarer_with_plur);
    fr_catalog.lexicon.push(lexeme(
        "fr",
        UPos::Det,
        "le",
        &[
            ("le", &["Gender=Masc", "Number=Sing"]),
            ("la", &["Gender=Fem", "Number=Sing"]),
            ("les", &["Gender=Masc", "Number=Plur"]),
            ("les", &["Gender=Fem", "Number=Plur"]),
        ],
        &["uast:definite_article"],
    ));

    let es_resources = LanguageResources {
        language: &es,
        catalog: &es_catalog,
        profile: &es_profile,
    };
    let fr_resources = LanguageResources {
        language: &fr,
        catalog: &fr_catalog,
        profile: &fr_profile,
    };

    let analysis =
        SentenceAnalysis::read_with_language_data("viviendas", es_resources).expect("reads plural");

    let realized = analysis
        .realize_with_language_data(es_resources, fr_resources, &[])
        .expect("selects plural-capable synonym over singular-only high-frequency synonym");
    assert_eq!(realized, "Bâtiments");
}

#[test]
fn invalid_heads_explicit_overrides_false_friends_and_bare_predicates_behave_safely() {
    let en = tag("en");
    let es = tag("es");
    let de = tag("de");
    let ru = tag("ru");

    // 1. An out-of-range head must return Err rather than panicking.
    let mut bad = DependencyAnalysis::from_conllu(
        "1\tis\tbe\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n",
    )
    .expect("parses conllu");
    bad.words[0].head = Some(99);
    bad.words[0].relation = "cop".parse().expect("cop relation");
    bad.words[0].concept = Some(ConceptId::COPULA);
    let err = Translator::new()
        .in_profile(&en, LanguageProfile::english())
        .in_profile(&tag("ja"), LanguageProfile::japanese())
        .translate(&bad, &en, &tag("ja"));
    assert!(err.is_err(), "out-of-range head must return Err, not panic");

    // 2. An explicit `say` override clears any stale source concept so target
    // realization and chained hops follow the overridden lemma.
    let house = SentenceAnalysis::read("The house is big.", &en).expect("reads English");
    let overridden = house
        .realize(&en, &es, &[("house".to_string(), "gato".to_string())])
        .expect("explicit override to a different concept-tagged target entry succeeds");
    assert_eq!(overridden, "El gato es grande.");

    // 3. Unmapped concepts must not turn into unannotated false friends.
    let mut en_cat = Catalog::seed_english();
    en_cat.lexicon.push(lexeme(
        "en",
        UPos::Noun,
        "pie",
        &[("pie", &["Number=Sing"])],
        &["uast:pastry"],
    ));
    let mut es_cat = Catalog::seed_spanish();
    es_cat.lexicon.push(lexeme(
        "es",
        UPos::Noun,
        "pie",
        &[("pie", &["Gender=Masc", "Number=Sing"])],
        &[],
    ));
    let en_prof = LanguageProfile::english();
    let es_prof = LanguageProfile::spanish();
    let pie = SentenceAnalysis::read_with_language_data(
        "pie",
        LanguageResources {
            language: &en,
            catalog: &en_cat,
            profile: &en_prof,
        },
    )
    .expect("reads English pie");
    assert!(
        pie.realize_with_language_data(
            LanguageResources {
                language: &en,
                catalog: &en_cat,
                profile: &en_prof,
            },
            LanguageResources {
                language: &es,
                catalog: &es_cat,
                profile: &es_prof,
            },
            &[],
        )
        .is_err(),
        "unmapped concept must not silently match a false friend"
    );

    // 4. Bare Russian predicate inserts the required present copula into a
    // verbal-predicate target ("Book is big.", never verbless "Book big.").
    let ru_bare = SentenceAnalysis::read("Книга большая.", &ru).expect("reads Russian");
    assert_eq!(
        ru_bare
            .realize(&ru, &en, &[])
            .expect("ru -> en inserts copula"),
        "Book is big."
    );

    // 5. German plural of Haus is Häuser, not regular-suffix Hause.
    let casas = SentenceAnalysis::read("Casas.", &es).expect("reads Spanish plural");
    assert_eq!(
        casas.realize(&es, &de, &[]).expect("es -> de plural"),
        "Häuser."
    );
}
