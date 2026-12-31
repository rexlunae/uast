//! External license-tracked linguistic data packs: importing UniMorph
//! paradigms, CoNLL-U treebanks, and concept-link TSVs into JSON packs that
//! extend detection, analysis, and multi-target realization without recompiling.

use std::path::PathBuf;
use uast_core::{
    Agreement, FeatureName, LanguageTag, Linearization, Rule, Side, UPos, UniversalRelation,
};
use uast_natural_language::{
    CaseMarking, ClauseOrder, LanguagePack, LanguageProfile, NullSubject, NumberFormat,
    Orthography, PackMetadata, PackStore, Predicate,
};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a language tag")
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

#[test]
fn pack_built_from_unimorph_and_concepts_roundtrips_through_disk_and_translates() {
    let it = tag("it");
    let mut pack = LanguagePack::new(PackMetadata {
        name: "Italian Test Pack".to_string(),
        language: it.clone(),
        version: "0.1.0".to_string(),
        license: "CC-BY-SA-4.0".to_string(),
        source: Some("https://unimorph.github.io/".to_string()),
    })
    .with_profile(french_profile());

    let imported_forms = pack
        .import_unimorph(
            "# Italian paradigms\n\
             il\til\tDET;MASC;SG\n\
             il\tla\tDET;FEM;SG\n\
             il\ti\tDET;MASC;PL\n\
             il\tle\tDET;FEM;PL\n\
             dimora\tdimora\tN;FEM;SG\n\
             dimora\tdimore\tN;FEM;PL\n\
             essere\tè\tAUX;IND;PRS;3;SG\n\
             essere\tsono\tAUX;IND;PRS;3;PL\n\
             vasto\tvasto\tADJ;MASC;SG\n\
             vasto\tvasta\tADJ;FEM;SG\n\
             vasto\tvasti\tADJ;MASC;PL\n\
             vasto\tvaste\tADJ;FEM;PL\n",
        )
        .expect("imports UniMorph");
    assert_eq!(imported_forms, 12);

    let imported_concepts = pack
        .import_concept_tsv(
            "# Concept links\n\
             il\tuast:definite_article\tDET\n\
             dimora\tuast:house\tNOUN\n\
             essere\tuast:copula\tAUX\n\
             vasto\tuast:big\tADJ\n",
        )
        .expect("imports concepts");
    assert_eq!(imported_concepts, 4);

    let dir: PathBuf = std::env::temp_dir().join(format!(
        "uast-pack-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("it.json");
    pack.write_file(&path).expect("writes pack JSON");

    let mut store = PackStore::with_builtins();
    assert!(!store.supports_pair(&tag("en"), &it));
    assert_eq!(store.load_dir(&dir).expect("loads dir"), 1);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(store.supports_pair(&tag("en"), &it));
    assert!(store.supports_pair(&it, &tag("de")));

    // Detection now identifies Italian from the loaded pack.
    assert_eq!(
        store.detect_language("La dimora è vasta."),
        Some(it.clone())
    );

    // Bidirectional concept-mediated translation with zero pairwise tables.
    assert_eq!(
        store
            .translate_sentence("The house is big.", &tag("en"), &it, &[])
            .expect("en -> it"),
        "La dimora è vasta."
    );
    assert_eq!(
        store
            .translate_sentence("La dimora è vasta.", &it, &tag("en"), &[])
            .expect("it -> en"),
        "The house is big."
    );
    assert_eq!(
        store
            .translate_sentence("La dimora è vasta.", &it, &tag("es"), &[])
            .expect("it -> es"),
        "La casa es grande."
    );
    assert_eq!(
        store
            .translate_sentence("La dimora è vasta.", &it, &tag("de"), &[])
            .expect("it -> de"),
        "Das Haus ist groß."
    );
}

#[test]
fn pack_extends_existing_russian_language_with_unimorph_and_conllu() {
    let ru = tag("ru");
    let mut pack = LanguagePack::new(PackMetadata {
        name: "Russian Extension".to_string(),
        language: ru.clone(),
        version: "0.1.0".to_string(),
        license: "CC-BY-SA-4.0".to_string(),
        source: None,
    });
    pack.import_unimorph(
        "видеть\tвидел\tV;IND;PST;MASC;SG\n\
         дом\tдома\tN;MASC;NOM;PL\n",
    )
    .expect("imports Russian forms");
    let sentences = pack
        .import_conllu(
            "1\tСобака\tсобака\tNOUN\t_\tGender=Fem|Number=Sing|Case=Nom\t2\tnsubj\t_\t_\n\
             2\tвидела\tвидеть\tVERB\t_\tGender=Fem|Number=Sing|Tense=Past\t0\troot\t_\t_\n\
             3\tдом\tдом\tNOUN\t_\tGender=Masc|Number=Sing|Case=Acc\t2\tobj\t_\t_\n",
        )
        .expect("imports CoNLL-U");
    assert_eq!(sentences, 1);

    let mut store = PackStore::with_builtins();
    store.add(pack);
    // Bare `saw` carries no subject gender (`видел` vs `видела`), so Russian
    // refuses rather than guessing masculine; clauses with explicit masculine
    // or feminine subjects resolve the agreeing past verb cleanly.
    assert!(
        store
            .translate_sentence("saw", &tag("en"), &ru, &[])
            .is_err(),
        "bare English `saw` has no gender for Russian `видел`/`видела`"
    );
    assert_eq!(
        store
            .translate_sentence("The man saw the house.", &tag("en"), &ru, &[])
            .expect("en masc past -> ru past via pack"),
        "Человек видел дом."
    );
    assert_eq!(
        store
            .translate_sentence("The dog saw the house.", &tag("en"), &ru, &[])
            .expect("en fem past -> ru past via pack"),
        "Собака видела дом."
    );
}

#[test]
fn malformed_unimorph_and_concept_tsv_are_rejected_with_errors() {
    let mut pack = LanguagePack::new(PackMetadata {
        name: "Invalid".to_string(),
        language: tag("fr"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    assert!(pack.import_unimorph("only_two\tcolumns").is_err());
    assert!(pack.import_unimorph("a\tb\tN;UNKNOWN_TAG").is_err());
    assert!(pack.import_unimorph("a\tb\tSG;NOM").is_err());
    assert!(pack.import_concept_tsv("only_one_column").is_err());
    assert!(pack.import_concept_tsv("maison\tnot_a_concept").is_err());
}

#[test]
fn merged_packs_preserve_licenses_and_reject_empty_fusions() {
    let mut first = LanguagePack::new(PackMetadata {
        name: "French UniMorph".to_string(),
        language: tag("fr"),
        version: "0.1.0".to_string(),
        license: "CC-BY-SA-3.0".to_string(),
        source: Some("https://unimorph.github.io/".to_string()),
    });
    first
        .import_unimorph("maison\tmaison\tN;FEM;SG\n")
        .expect("imports first");

    let mut second = LanguagePack::new(PackMetadata {
        name: "French OMW".to_string(),
        language: tag("fr"),
        version: "0.2.0".to_string(),
        license: "MIT".to_string(),
        source: Some("https://omwn.org/".to_string()),
    });
    second
        .import_concept_tsv("maison\tuast:house\tNOUN\n")
        .expect("imports second");

    first.merge(second.clone());
    assert_eq!(first.contributors.len(), 1);
    assert_eq!(first.contributors[0].license, "MIT");
    assert_eq!(
        first.contributors[0].source.as_deref(),
        Some("https://omwn.org/")
    );
    let roundtrip = LanguagePack::from_json(&first.to_json().expect("json")).expect("roundtrip");
    assert_eq!(roundtrip.contributors, first.contributors);

    // A profile containing a fusion with empty component forms must be rejected on load.
    let mut bad_profile = french_profile();
    bad_profile.fusions.push(uast_natural_language::Fusion {
        token: "du".to_string(),
        forms: Vec::new(),
    });
    let bad_pack = LanguagePack::new(PackMetadata {
        name: "Bad".to_string(),
        language: tag("fr"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    })
    .with_profile(bad_profile);
    let bad_json = bad_pack.to_json().expect("serializes");
    assert!(
        LanguagePack::from_json(&bad_json).is_err(),
        "empty fusion must be rejected by from_json"
    );
}

#[test]
fn conllu_homographs_dialect_detection_dialect_concepts_and_russian_company_work() {
    // 1. CoNLL-U homograph (`run` as NOUN and VERB) preserves both word classes.
    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "Homographs".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack
        .import_conllu(
            "1\trun\trun\tNOUN\t_\tNumber=Sing\t0\troot\t_\t_\n\n\
             1\truns\trun\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n",
        )
        .expect("imports both POS");
    let run_classes: Vec<_> = en_pack
        .catalog
        .lexicon
        .iter()
        .filter(|e| e.headword == "run")
        .filter_map(|e| e.upos)
        .collect();
    assert!(run_classes.contains(&uast_core::UPos::Noun));
    assert!(run_classes.contains(&uast_core::UPos::Verb));

    // 2. Dialect pack (`es-MX`) is detected from its regional vocabulary AND
    // dialect concept-only links keep base `es` inflections & UPos.
    let mut mx_pack = LanguagePack::new(PackMetadata {
        name: "Mexican Spanish".to_string(),
        language: tag("es-MX"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    mx_pack
        .import_unimorph("chavo\tchavo\tN;MASC;SG\n")
        .expect("regional noun");
    mx_pack
        .import_concept_tsv("casa\tuast:dwelling\n")
        .expect("dialect concept link without inflections");

    let mut store = PackStore::with_builtins();
    store.add(mx_pack);
    assert_eq!(store.detect_language("chavo"), Some(tag("es-MX")));
    // When English wins the graded decision on a lexical tie with the regional
    // Spanish pack, the English hypothesis is returned — never es-MX.
    assert_eq!(store.detect_language("chavo hello colour"), Some(tag("en")));

    let (mx_catalog, _) = store
        .language_resources(&tag("es-MX"))
        .expect("es-MX resources");
    let casa = mx_catalog
        .lexicon
        .iter()
        .find(|entry| entry.headword == "casa")
        .expect("merged casa entry");
    assert_eq!(casa.upos, Some(uast_core::UPos::Noun));
    assert!(
        !casa.inflections.is_empty(),
        "dialect concept link must keep base Spanish inflections"
    );
    // Regional concept override must NOT be merged with base `uast:house` into
    // an ambiguous multi-concept entry.
    assert_eq!(
        casa.concepts
            .iter()
            .map(uast_core::ConceptId::as_str)
            .collect::<Vec<_>>(),
        vec!["uast:dwelling"]
    );

    // 2b. A word shared across TWO regional packs (`es-MX` and `es-AR`) must
    // vote for base `es`, not falsely identify whichever region was loaded first.
    let mut mx_shared = LanguagePack::new(PackMetadata {
        name: "MX Shared".to_string(),
        language: tag("es-MX"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    mx_shared
        .import_unimorph("panamericano\tpanamericano\tN;MASC;SG\n")
        .expect("mx shared");
    let mut ar_shared = LanguagePack::new(PackMetadata {
        name: "AR Shared".to_string(),
        language: tag("es-AR"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ar_shared
        .import_unimorph("panamericano\tpanamericano\tN;MASC;SG\n")
        .expect("ar shared");
    store.add(mx_shared);
    store.add(ar_shared);
    assert_eq!(
        store.detect_language("panamericano"),
        Some(tag("es")),
        "shared word across es-MX and es-AR must detect base es, not one region"
    );

    // 3. Loading a Russian vocabulary pack must not disable built-in Russian
    // LLC company-form analysis.
    let mut ru_pack = LanguagePack::new(PackMetadata {
        name: "Russian Extra".to_string(),
        language: tag("ru"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ru_pack
        .import_unimorph("дом\tдома\tN;MASC;NOM;PL\n")
        .expect("russian form");
    store.add(ru_pack);
    let translated = store
        .translate_sentence(
            "Общество с ограниченной ответственностью «ИБС Экспертиза»",
            &tag("ru"),
            &tag("en"),
            &[],
        )
        .expect("Russian LLC phrase still translates with Russian pack loaded");
    assert_eq!(translated, "Company with limited liability «IBS Expertise»");
}

#[test]
fn same_pos_homographs_in_pack_preserve_distinct_senses_and_paradigms() {
    use uast_core::{ConceptId, Feature, FeatureName, FeatureValue, Inflection, Lexeme};

    let assets: ConceptId = "uast:financial_assets".parse().expect("concept");
    let city: ConceptId = "uast:capital_city".parse().expect("concept");

    let mut es_pack = LanguagePack::new(PackMetadata {
        name: "Spanish Homographs".to_string(),
        language: tag("es"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "capital".to_string(),
        language: tag("es"),
        upos: Some(UPos::Noun),
        concepts: vec![assets.clone()],
        inflections: vec![Inflection {
            form: "capitales_activos".to_string(),
            features: vec![
                "Gender=Masc".parse().expect("feature"),
                Feature::new(FeatureName::NUMBER, FeatureValue::PLUR),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "capital".to_string(),
        language: tag("es"),
        upos: Some(UPos::Noun),
        concepts: vec![city.clone()],
        inflections: vec![Inflection {
            form: "capitales_ciudad".to_string(),
            features: vec![
                "Gender=Fem".parse().expect("feature"),
                Feature::new(FeatureName::NUMBER, FeatureValue::PLUR),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "English Homograph Targets".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack.catalog.lexicon.push(Lexeme {
        headword: "equity".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![assets],
        inflections: vec![Inflection {
            form: "equities".to_string(),
            features: vec![Feature::new(FeatureName::NUMBER, FeatureValue::PLUR)],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    en_pack.catalog.lexicon.push(Lexeme {
        headword: "metropolis".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![city],
        inflections: vec![Inflection {
            form: "metropolises".to_string(),
            features: vec![Feature::new(FeatureName::NUMBER, FeatureValue::PLUR)],
            dialect: None,
        }],
        ..Lexeme::default()
    });

    let mut store = PackStore::with_builtins();
    store.add(es_pack);
    store.add(en_pack);

    assert_eq!(
        store
            .translate_sentence("capitales_activos", &tag("es"), &tag("en"), &[])
            .expect("assets homograph translates"),
        "Equities"
    );
    assert_eq!(
        store
            .translate_sentence("capitales_ciudad", &tag("es"), &tag("en"), &[])
            .expect("city homograph translates"),
        "Metropolises"
    );
}

#[test]
fn treebank_frequent_verb_does_not_hide_less_frequent_noun_in_noun_phrase() {
    let conllu = "\
# text = book
1\tbook\tbook\tNOUN\t_\tNumber=Sing\t0\troot\t_\t_

# text = book
1\tbook\tbook\tVERB\t_\tVerbForm=Inf\t0\troot\t_\t_

# text = book
1\tbook\tbook\tVERB\t_\tVerbForm=Inf\t0\troot\t_\t_
";
    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "English Treebank Homograph".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack.import_conllu(conllu).expect("imports conllu");
    en_pack
        .import_concept_tsv("book\tuast:book\tNOUN\n")
        .expect("links noun book");

    let mut store = PackStore::with_builtins();
    store.add(en_pack);

    let (catalog, profile) = store
        .language_resources(&tag("en"))
        .expect("resolved english resources");
    let analysis = uast_natural_language::Chunker::new(&catalog, &profile)
        .analyse("The book is big.", &tag("en"))
        .expect("noun reading recovered inside noun phrase despite more frequent verb");
    assert_eq!(analysis.words[1].form, "book");
    assert_eq!(analysis.words[1].upos, UPos::Noun);
    assert!(
        analysis.words[1]
            .features
            .iter()
            .all(|f| f.name.as_str() != "VerbForm"),
        "verb features must not leak into the recovered noun: {:?}",
        analysis.words[1].features
    );

    // Even when the competing verb carries conflicting plural features
    // (`Number=Plur|Tense=Pres`), agreement must read the noun entry, not the verb.
    let plural_verb_conllu = "\
# text = book
1\tbook\tbook\tNOUN\t_\tNumber=Sing\t0\troot\t_\t_

# text = book
1\tbook\tbook\tVERB\t_\tNumber=Plur|Tense=Pres|VerbForm=Fin\t0\troot\t_\t_

# text = book
1\tbook\tbook\tVERB\t_\tNumber=Plur|Tense=Pres|VerbForm=Fin\t0\troot\t_\t_
";
    let mut en_pl_pack = LanguagePack::new(PackMetadata {
        name: "English Plural Verb Homograph".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pl_pack
        .import_conllu(plural_verb_conllu)
        .expect("imports plural verb conllu");
    let mut pl_store = PackStore::with_builtins();
    pl_store.add(en_pl_pack);
    let (pl_catalog, pl_profile) = pl_store
        .language_resources(&tag("en"))
        .expect("resolved english resources");
    let pl_analysis = uast_natural_language::Chunker::new(&pl_catalog, &pl_profile)
        .analyse("The book is big.", &tag("en"))
        .expect("competing plural verb must not break singular subject agreement");
    assert_eq!(pl_analysis.words[1].upos, UPos::Noun);
    assert!(
        pl_analysis.words[1]
            .features
            .contains(&"Number=Sing".parse().expect("feature")),
        "recovered noun must keep Number=Sing: {:?}",
        pl_analysis.words[1].features
    );
}

#[test]
fn uppercase_cyrillic_override_replaces_concept_cleanly() {
    let store = PackStore::with_builtins();
    let translated = store
        .translate_sentence(
            "Дом.",
            &tag("ru"),
            &tag("en"),
            &[("ДОМ".to_string(), "book".to_string())],
        )
        .expect("uppercase Cyrillic override must be accepted");
    assert_eq!(translated, "Book.");
}

#[test]
fn regional_spelling_aliases_preserve_dialect_evidence_when_unique() {
    use uast_core::{Lexeme, Spelling};

    let mut mx = LanguagePack::new(PackMetadata {
        name: "MX Aliases".to_string(),
        language: tag("es-MX"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    mx.catalog.lexicon.push(Lexeme {
        headword: "casa".to_string(),
        language: tag("es-MX"),
        upos: Some(UPos::Noun),
        spellings: vec![
            Spelling {
                form: "cantoncito".to_string(),
                dialect: None,
            },
            Spelling {
                form: "moradita".to_string(),
                dialect: None,
            },
        ],
        ..Lexeme::default()
    });

    let mut ar = LanguagePack::new(PackMetadata {
        name: "AR Aliases".to_string(),
        language: tag("es-AR"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ar.catalog.lexicon.push(Lexeme {
        headword: "casa".to_string(),
        language: tag("es-AR"),
        upos: Some(UPos::Noun),
        spellings: vec![Spelling {
            form: "moradita".to_string(),
            dialect: None,
        }],
        ..Lexeme::default()
    });

    let mut store = PackStore::with_builtins();
    store.add(mx);
    store.add(ar);

    assert_eq!(
        store.detect_language("cantoncito"),
        Some(tag("es-MX")),
        "untagged spelling alias unique to es-MX must detect es-MX"
    );
    assert_eq!(
        store.detect_language("moradita"),
        Some(tag("es")),
        "spelling alias shared across es-MX and es-AR must detect base es"
    );
}

#[test]
fn standalone_spanish_noun_with_lower_priority_verb_keeps_noun_reading() {
    use uast_core::{ConceptId, Inflection, Lexeme};

    let song: ConceptId = "uast:song".parse().expect("concept");
    let sing: ConceptId = "uast:sing".parse().expect("concept");

    let mut es_pack = LanguagePack::new(PackMetadata {
        name: "Spanish Canto Homograph".to_string(),
        language: tag("es"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "canto".to_string(),
        language: tag("es"),
        upos: Some(UPos::Noun),
        concepts: vec![song.clone()],
        inflections: vec![Inflection {
            form: "canto".to_string(),
            features: vec![
                "Gender=Masc".parse().expect("feature"),
                "Number=Sing".parse().expect("feature"),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "cantar".to_string(),
        language: tag("es"),
        upos: Some(UPos::Verb),
        concepts: vec![sing.clone()],
        inflections: vec![Inflection {
            form: "canto".to_string(),
            features: vec![
                "Mood=Ind".parse().expect("feature"),
                "Number=Sing".parse().expect("feature"),
                "Person=1".parse().expect("feature"),
                "Tense=Pres".parse().expect("feature"),
                "VerbForm=Fin".parse().expect("feature"),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "hablar".to_string(),
        language: tag("es"),
        upos: Some(UPos::Verb),
        concepts: vec!["uast:speak".parse().expect("concept")],
        inflections: vec![Inflection {
            form: "hablo".to_string(),
            features: vec![
                "Mood=Ind".parse().expect("feature"),
                "Number=Sing".parse().expect("feature"),
                "Person=1".parse().expect("feature"),
                "Tense=Pres".parse().expect("feature"),
                "VerbForm=Fin".parse().expect("feature"),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "English Song/Sing".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack.catalog.lexicon.push(Lexeme {
        headword: "song".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![song],
        inflections: vec![Inflection {
            form: "song".to_string(),
            features: vec!["Number=Sing".parse().expect("feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    en_pack.catalog.lexicon.push(Lexeme {
        headword: "sing".to_string(),
        language: tag("en"),
        upos: Some(UPos::Verb),
        concepts: vec![sing],
        ..Lexeme::default()
    });

    let mut store = PackStore::with_builtins();
    store.add(es_pack);
    store.add(en_pack);

    // Standalone "Canto." must keep its preferred noun reading ("Song."), not
    // become a null-subject verb clause ("Sing.").
    assert_eq!(
        store
            .translate_sentence("Canto.", &tag("es"), &tag("en"), &[])
            .expect("preferred noun translates"),
        "Song."
    );
    // An unambiguous one-word null-subject verb clause ("Hablo.") still parses as a Verb.
    let (es_cat, es_prof) = store.language_resources(&tag("es")).expect("es resources");
    let verb_analysis = uast_natural_language::Chunker::new(&es_cat, &es_prof)
        .analyse("Hablo.", &tag("es"))
        .expect("unambiguous one-word Spanish verb clause still parses");
    assert_eq!(verb_analysis.words[0].upos, UPos::Verb);
}

#[test]
fn complementary_json_pack_rows_coalesce_concept_and_paradigm() {
    use uast_core::{ConceptId, Feature, FeatureName, FeatureValue, Inflection, Lexeme};

    let skiff: ConceptId = "uast:skiff".parse().expect("concept");

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "English Split Rows".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    // Row 1: paradigm only (no concept).
    en_pack.catalog.lexicon.push(Lexeme {
        headword: "skiff".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        inflections: vec![Inflection {
            form: "skiffs".to_string(),
            features: vec![Feature::new(FeatureName::NUMBER, FeatureValue::PLUR)],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    // Row 2: concept link only (no inflections).
    en_pack.catalog.lexicon.push(Lexeme {
        headword: "skiff".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![skiff.clone()],
        ..Lexeme::default()
    });
    // Round-trip through JSON so PackStore receives the raw split rows.
    let en_pack = LanguagePack::from_json(&en_pack.to_json().expect("to json")).expect("from json");

    let mut es_pack = LanguagePack::new(PackMetadata {
        name: "Spanish Skiff".to_string(),
        language: tag("es"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "esquife".to_string(),
        language: tag("es"),
        upos: Some(UPos::Noun),
        concepts: vec![skiff],
        inflections: vec![Inflection {
            form: "esquifes".to_string(),
            features: vec![
                "Gender=Masc".parse().expect("feature"),
                Feature::new(FeatureName::NUMBER, FeatureValue::PLUR),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });

    let mut store = PackStore::with_builtins();
    store.add(en_pack);
    store.add(es_pack);

    assert_eq!(
        store
            .translate_sentence("Skiffs.", &tag("en"), &tag("es"), &[])
            .expect("coalesced split rows translate inflected plural"),
        "Esquifes."
    );
}

#[test]
fn homograph_with_inflected_sense_and_concept_only_sense_stays_distinct() {
    use uast_core::{ConceptId, Feature, FeatureName, FeatureValue, Inflection, Lexeme};

    let city: ConceptId = "uast:capital_city".parse().expect("concept");
    let finance: ConceptId = "uast:financial_assets".parse().expect("concept");

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "English Capital Split".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    // City sense carries plural `capitals`.
    en_pack.catalog.lexicon.push(Lexeme {
        headword: "capital".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![city.clone()],
        inflections: vec![Inflection {
            form: "capitals".to_string(),
            features: vec![Feature::new(FeatureName::NUMBER, FeatureValue::PLUR)],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    // Finance sense has a disjoint concept and no inflections.
    en_pack.catalog.lexicon.push(Lexeme {
        headword: "capital".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![finance],
        ..Lexeme::default()
    });
    let en_pack = LanguagePack::from_json(&en_pack.to_json().expect("to json")).expect("from json");

    let mut es_pack = LanguagePack::new(PackMetadata {
        name: "Spanish Capital City".to_string(),
        language: tag("es"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "capital".to_string(),
        language: tag("es"),
        upos: Some(UPos::Noun),
        concepts: vec![city],
        inflections: vec![Inflection {
            form: "capitales".to_string(),
            features: vec![
                "Gender=Fem".parse().expect("feature"),
                Feature::new(FeatureName::NUMBER, FeatureValue::PLUR),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });

    let mut store = PackStore::with_builtins();
    store.add(en_pack);
    store.add(es_pack);

    assert_eq!(
        store
            .translate_sentence("Capitals.", &tag("en"), &tag("es"), &[])
            .expect("inflected city sense must remain uniquely identifiable"),
        "Capitales."
    );
}

#[test]
fn unlinked_paradigm_with_multiple_senses_never_invents_meaning_in_either_row_order() {
    use uast_core::{ConceptId, Feature, FeatureName, FeatureValue, Inflection, Lexeme};

    let coin: ConceptId = "uast:coin_unit".parse().expect("concept");
    let value: ConceptId = "uast:monetary_value".parse().expect("concept");

    let mut es_pack = LanguagePack::new(PackMetadata {
        name: "Spanish Penny Targets".to_string(),
        language: tag("es"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "moneda".to_string(),
        language: tag("es"),
        upos: Some(UPos::Noun),
        concepts: vec![coin.clone()],
        inflections: vec![Inflection {
            form: "monedas".to_string(),
            features: vec![
                "Gender=Fem".parse().expect("feature"),
                Feature::new(FeatureName::NUMBER, FeatureValue::PLUR),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "valor".to_string(),
        language: tag("es"),
        upos: Some(UPos::Noun),
        concepts: vec![value.clone()],
        inflections: vec![Inflection {
            form: "valores".to_string(),
            features: vec![
                "Gender=Masc".parse().expect("feature"),
                Feature::new(FeatureName::NUMBER, FeatureValue::PLUR),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });

    for coin_first in [true, false] {
        let mut en_pack = LanguagePack::new(PackMetadata {
            name: "English Penny Ambiguous".to_string(),
            language: tag("en"),
            version: "0.1.0".to_string(),
            license: "MIT".to_string(),
            source: None,
        });
        let coin_row = Lexeme {
            headword: "penny".to_string(),
            language: tag("en"),
            upos: Some(UPos::Noun),
            concepts: vec![coin.clone()],
            ..Lexeme::default()
        };
        let value_row = Lexeme {
            headword: "penny".to_string(),
            language: tag("en"),
            upos: Some(UPos::Noun),
            concepts: vec![value.clone()],
            ..Lexeme::default()
        };
        let unlinked_pence = Lexeme {
            headword: "penny".to_string(),
            language: tag("en"),
            upos: Some(UPos::Noun),
            inflections: vec![Inflection {
                form: "pence".to_string(),
                features: vec![Feature::new(FeatureName::NUMBER, FeatureValue::PLUR)],
                dialect: None,
            }],
            ..Lexeme::default()
        };
        if coin_first {
            en_pack.catalog.lexicon.push(coin_row);
            en_pack.catalog.lexicon.push(value_row);
        } else {
            en_pack.catalog.lexicon.push(value_row);
            en_pack.catalog.lexicon.push(coin_row);
        }
        en_pack.catalog.lexicon.push(unlinked_pence);
        let en_pack =
            LanguagePack::from_json(&en_pack.to_json().expect("to json")).expect("from json");

        let mut store = PackStore::with_builtins();
        store.add(en_pack);
        store.add(es_pack.clone());

        assert!(
            store
                .translate_sentence("Pence.", &tag("en"), &tag("es"), &[])
                .is_err(),
            "unlinked paradigm with multiple senses must not invent a sense (coin_first={coin_first})"
        );
    }
}

#[test]
fn one_word_imperative_command_keeps_verb_reading_despite_pack_noun() {
    use uast_core::{Inflection, Lexeme};

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "English Run Noun".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack.catalog.lexicon.push(Lexeme {
        headword: "run".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        inflections: vec![Inflection {
            form: "run".to_string(),
            features: vec!["Number=Sing".parse().expect("feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    });

    let mut store = PackStore::with_builtins();
    store.add(en_pack);

    let (en_cat, en_prof) = store.language_resources(&tag("en")).expect("en resources");
    // With exclamation mark ("Run!"), the command cue selects the imperative verb.
    let analysis = uast_natural_language::Chunker::new(&en_cat, &en_prof)
        .analyse("Run!", &tag("en"))
        .expect("explicit imperative verb must still parse for one-word command");
    assert_eq!(analysis.words[0].upos, UPos::Verb);
    assert!(
        analysis.words[0]
            .features
            .contains(&"Mood=Imp".parse().expect("feature")),
        "expected Mood=Imp on imperative root: {:?}",
        analysis.words[0].features
    );

    // Without command punctuation ("Run."), the preferred noun label is preserved
    // rather than overridden by the lower-priority imperative verb.
    assert!(
        uast_natural_language::Chunker::new(&en_cat, &en_prof)
            .analyse("Run.", &tag("en"))
            .is_err(),
        "isolated noun label without command punctuation must fall back to noun"
    );
    let noun_reading = store
        .read_sentence("Run.", &tag("en"))
        .expect("isolated noun label reads via single-word fallback");
    assert_eq!(noun_reading.analysis.words[0].upos, UPos::Noun);
}

#[test]
fn split_pack_rows_keep_earlier_slot_priority_over_intervening_verb() {
    use uast_core::{ConceptId, Inflection, Lexeme};

    let song: ConceptId = "uast:song".parse().expect("concept");
    let sing: ConceptId = "uast:sing".parse().expect("concept");

    let mut es_pack = LanguagePack::new(PackMetadata {
        name: "Spanish Split Priority".to_string(),
        language: tag("es"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    // Row 1: noun paradigm first (higher priority).
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "canto".to_string(),
        language: tag("es"),
        upos: Some(UPos::Noun),
        inflections: vec![Inflection {
            form: "canto".to_string(),
            features: vec![
                "Gender=Masc".parse().expect("feature"),
                "Number=Sing".parse().expect("feature"),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    // Row 2: competing verb in between.
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "cantar".to_string(),
        language: tag("es"),
        upos: Some(UPos::Verb),
        concepts: vec![sing],
        inflections: vec![Inflection {
            form: "canto".to_string(),
            features: vec![
                "Mood=Ind".parse().expect("feature"),
                "Number=Sing".parse().expect("feature"),
                "Person=1".parse().expect("feature"),
                "Tense=Pres".parse().expect("feature"),
                "VerbForm=Fin".parse().expect("feature"),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    // Row 3: noun concept later.
    es_pack.catalog.lexicon.push(Lexeme {
        headword: "canto".to_string(),
        language: tag("es"),
        upos: Some(UPos::Noun),
        concepts: vec![song.clone()],
        ..Lexeme::default()
    });
    let es_pack = LanguagePack::from_json(&es_pack.to_json().expect("to json")).expect("from json");

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "English Song Target".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack.catalog.lexicon.push(Lexeme {
        headword: "song".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![song],
        inflections: vec![Inflection {
            form: "song".to_string(),
            features: vec!["Number=Sing".parse().expect("feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    });

    let mut store = PackStore::with_builtins();
    store.add(es_pack);
    store.add(en_pack);

    assert_eq!(
        store
            .translate_sentence("Canto.", &tag("es"), &tag("en"), &[])
            .expect("coalesced noun keeps its earlier slot priority ahead of intervening verb"),
        "Song."
    );
}

#[test]
fn bare_unlinked_form_before_imperative_and_untyped_row_before_noun_preserve_readings() {
    use uast_core::{ConceptId, Inflection, Lexeme};

    // 1. An unlinked bare inflection before a concept-linked imperative row must
    // not mask `Mood=Imp` when coalesced.
    let sprint: ConceptId = "uast:sprint".parse().expect("concept");
    let mut bare_then_imp = LanguagePack::new(PackMetadata {
        name: "English Bare Before Imperative".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    bare_then_imp.catalog.lexicon.push(Lexeme {
        headword: "sprint".to_string(),
        language: tag("en"),
        upos: Some(UPos::Verb),
        inflections: vec![Inflection {
            form: "sprint".to_string(),
            features: Vec::new(),
            dialect: None,
        }],
        ..Lexeme::default()
    });
    bare_then_imp.catalog.lexicon.push(Lexeme {
        headword: "sprint".to_string(),
        language: tag("en"),
        upos: Some(UPos::Verb),
        concepts: vec![sprint],
        inflections: vec![Inflection {
            form: "sprint".to_string(),
            features: vec!["Mood=Imp".parse().expect("feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    let bare_then_imp =
        LanguagePack::from_json(&bare_then_imp.to_json().expect("to json")).expect("from json");
    let mut store = PackStore::with_builtins();
    store.add(bare_then_imp);
    let command = store
        .read_sentence("Sprint!", &tag("en"))
        .expect("explicit imperative mood survives coalescing with earlier bare form");
    assert_eq!(command.analysis.words[0].upos, UPos::Verb);
    assert!(
        command.analysis.words[0]
            .features
            .contains(&"Mood=Imp".parse().expect("feature")),
        "expected Mood=Imp: {:?}",
        command.analysis.words[0].features
    );

    // 2. An untyped row before both typed noun and imperative verb senses must
    // not block `read_sentence("Run.", ...)` from selecting the typed noun.
    let run_noun: ConceptId = "uast:run_event".parse().expect("concept");
    let run_verb: ConceptId = "uast:run_action".parse().expect("concept");
    let mut untyped_first = LanguagePack::new(PackMetadata {
        name: "English Untyped Before Typed".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    untyped_first.catalog.lexicon.push(Lexeme {
        headword: "run".to_string(),
        language: tag("en"),
        upos: None,
        ..Lexeme::default()
    });
    untyped_first.catalog.lexicon.push(Lexeme {
        headword: "run".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![run_noun],
        inflections: vec![Inflection {
            form: "run".to_string(),
            features: vec!["Number=Sing".parse().expect("feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    untyped_first.catalog.lexicon.push(Lexeme {
        headword: "run".to_string(),
        language: tag("en"),
        upos: Some(UPos::Verb),
        concepts: vec![run_verb],
        inflections: vec![Inflection {
            form: "run".to_string(),
            features: vec!["Mood=Imp".parse().expect("feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    let untyped_first =
        LanguagePack::from_json(&untyped_first.to_json().expect("to json")).expect("from json");
    let mut untyped_store = PackStore::with_builtins();
    untyped_store.add(untyped_first);
    let label = untyped_store
        .read_sentence("Run.", &tag("en"))
        .expect("untyped row must not block typed noun fallback");
    assert_eq!(label.analysis.words[0].upos, UPos::Noun);

    // 3. When an unlinked row provides grammatical features (`Number=Plur`) and
    // the concept-linked row repeats the same surface form without features,
    // feature-bearing inflections must still win over bare copies.
    let skiff: ConceptId = "uast:skiff_boat".parse().expect("concept");
    let mut bare_annotated = LanguagePack::new(PackMetadata {
        name: "English Bare Annotated Skiff".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    bare_annotated.catalog.lexicon.push(Lexeme {
        headword: "skiff".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        inflections: vec![Inflection {
            form: "skiffs".to_string(),
            features: vec!["Number=Plur".parse().expect("feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    bare_annotated.catalog.lexicon.push(Lexeme {
        headword: "skiff".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![skiff.clone()],
        inflections: vec![Inflection {
            form: "skiffs".to_string(),
            features: Vec::new(),
            dialect: None,
        }],
        ..Lexeme::default()
    });
    let bare_annotated =
        LanguagePack::from_json(&bare_annotated.to_json().expect("to json")).expect("from json");
    let mut skiff_store = PackStore::with_builtins();
    skiff_store.add(bare_annotated);
    let skiffs = skiff_store
        .read_sentence("Skiffs.", &tag("en"))
        .expect("skiffs reads with plural feature");
    assert_eq!(skiffs.analysis.words[0].concept.as_ref(), Some(&skiff));
    assert!(
        skiffs.analysis.words[0]
            .features
            .contains(&"Number=Plur".parse().expect("feature")),
        "expected Number=Plur to survive bare annotated duplicate: {:?}",
        skiffs.analysis.words[0].features
    );

    // 4. In cross-tier dialect merging, a shared-concept untyped dialect row
    // must inherit base inflections ahead of a disjoint-concept typed homograph.
    let city: ConceptId = "uast:capital_city".parse().expect("concept");
    let finance: ConceptId = "uast:financial_assets".parse().expect("concept");
    let mut en_gb = LanguagePack::new(PackMetadata {
        name: "GB Capital Homographs".to_string(),
        language: tag("en-GB"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_gb.catalog.lexicon.push(Lexeme {
        headword: "capital".to_string(),
        language: tag("en-GB"),
        upos: None,
        concepts: vec![city.clone()],
        ..Lexeme::default()
    });
    en_gb.catalog.lexicon.push(Lexeme {
        headword: "capital".to_string(),
        language: tag("en-GB"),
        upos: Some(UPos::Noun),
        concepts: vec![finance],
        ..Lexeme::default()
    });
    let mut en_base = LanguagePack::new(PackMetadata {
        name: "Base Capital City".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_base.catalog.lexicon.push(Lexeme {
        headword: "capital".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![city.clone()],
        inflections: vec![Inflection {
            form: "capitals".to_string(),
            features: vec!["Number=Plur".parse().expect("feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    let mut gb_store = PackStore::with_builtins();
    gb_store.add(en_gb);
    gb_store.add(en_base);
    let gb_capitals = gb_store
        .read_sentence("Capitals.", &tag("en-GB"))
        .expect("en-GB inherits capitals onto matching city sense");
    assert_eq!(gb_capitals.analysis.words[0].concept.as_ref(), Some(&city));

    // 5. Moving a bare dialect copy behind an incoming marked base form must
    // not jump the base form ahead of the dialect's own marked spelling.
    let dwarf: ConceptId = "uast:dwarf_creature".parse().expect("concept");
    let mut en_us = LanguagePack::new(PackMetadata {
        name: "US Dwarf".to_string(),
        language: tag("en-US"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_us.catalog.lexicon.push(Lexeme {
        headword: "dwarf".to_string(),
        language: tag("en-US"),
        upos: Some(UPos::Noun),
        concepts: vec![dwarf.clone()],
        inflections: vec![
            Inflection {
                form: "dwarves".to_string(),
                features: Vec::new(),
                dialect: None,
            },
            Inflection {
                form: "dwarfs".to_string(),
                features: vec!["Number=Plur".parse().expect("feature")],
                dialect: None,
            },
        ],
        ..Lexeme::default()
    });
    let mut en_dwarf_base = LanguagePack::new(PackMetadata {
        name: "Base Dwarf".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_dwarf_base.catalog.lexicon.push(Lexeme {
        headword: "dwarf".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        concepts: vec![dwarf.clone()],
        inflections: vec![Inflection {
            form: "dwarves".to_string(),
            features: vec!["Number=Plur".parse().expect("feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    let mut es_dwarf = LanguagePack::new(PackMetadata {
        name: "Spanish Enano".to_string(),
        language: tag("es"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    es_dwarf.catalog.lexicon.push(Lexeme {
        headword: "enano".to_string(),
        language: tag("es"),
        upos: Some(UPos::Noun),
        concepts: vec![dwarf],
        inflections: vec![Inflection {
            form: "enanos".to_string(),
            features: vec![
                "Gender=Masc".parse().expect("feature"),
                "Number=Plur".parse().expect("feature"),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    let mut dwarf_store = PackStore::with_builtins();
    dwarf_store.add(en_us);
    dwarf_store.add(en_dwarf_base);
    dwarf_store.add(es_dwarf);
    let read_dwarves = dwarf_store
        .read_sentence("Dwarves.", &tag("en-US"))
        .expect("reading bare spelling recovers plural feature from base");
    assert!(
        read_dwarves.analysis.words[0]
            .features
            .contains(&"Number=Plur".parse().expect("feature")),
        "expected Number=Plur when reading dwarves: {:?}",
        read_dwarves.analysis.words[0].features
    );
    assert_eq!(
        dwarf_store
            .translate_sentence("Enanos.", &tag("es"), &tag("en-US"), &[])
            .expect("realization selects dialect marked spelling"),
        "Dwarfs."
    );
}

#[test]
fn single_conflicting_pack_word_does_not_override_statistical_evidence() {
    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "English Color".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack
        .import_unimorph("color\tcolor\tN;SG\n")
        .expect("english noun");

    let mut fr_pack = LanguagePack::new(PackMetadata {
        name: "French Maison".to_string(),
        language: tag("fr"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    fr_pack
        .import_unimorph("maison\tmaison\tN;FEM;SG\n")
        .expect("french noun");

    let mut store = PackStore::new();
    store.add(en_pack);
    store.add(fr_pack);
    assert_eq!(
        store.detect_language(
            "color Los viajeros recorrieron las montañas durante varios días y descansaron junto al río."
        ),
        None
    );
}

#[test]
fn closed_class_language_loanwords_do_not_override_graded_winner() {
    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "English Child".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack
        .import_unimorph("child\tchild\tN;SG\n")
        .expect("english noun");

    let mut es_pack = LanguagePack::new(PackMetadata {
        name: "Spanish Loanwords".to_string(),
        language: tag("es"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    es_pack
        .import_unimorph("hotel\thotel\tN;MASC;SG\nplaza\tplaza\tN;FEM;SG\n")
        .expect("spanish nouns");

    let mut store = PackStore::new();
    store.add(en_pack);
    store.add(es_pack);
    assert_eq!(
        store.detect_language("The child is not at the hotel or in the plaza."),
        Some(tag("en"))
    );
    // Without an English lexicon match, PackStore::detect_language filters
    // out en (lexicon_matches == 0) rather than letting es loanwords win.
    assert_eq!(
        store.detect_language("The boy is not at the hotel or in the plaza."),
        None
    );
}

#[test]
fn language_without_closed_class_data_overrides_closed_class_only_winner() {
    let mut kri_pack = LanguagePack::new(PackMetadata {
        name: "Krio Basics".to_string(),
        language: tag("kri"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    kri_pack
        .import_unimorph("dog\tdog\tN;SG\nos\tos\tN;SG\n")
        .expect("krio nouns");

    let mut store = PackStore::with_builtins();
    store.add(kri_pack);
    assert_eq!(store.detect_language("Di dog si di os."), Some(tag("kri")));
}
