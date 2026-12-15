//! Reading and writing Russian: subject-first, no article, and a noun's role
//! carried by its case rather than by its place.
//!
//! Russian is written with spaces and without articles, so a sentence is
//! little more than its words. What it has that German does not is a case
//! ending that changes the stem as well as the ending -- книга in the
//! accusative is книгу -- so the paradigm is where a form comes from and
//! nothing here is a suffix rule.
//!
//! ```text
//! Собака видит дом.   The dog sees the house.
//! ```

use uast_core::{
    DependencyAnalysis, Inflection, LanguageBearing, LanguageTag, Lexeme, UPos, UniversalRelation,
};
use uast_natural_language::{Catalog, Chunker, ClauseOrder, LanguageProfile, Realizer};

fn russian() -> LanguageTag {
    "ru".parse().expect("a language tag")
}

const SENTENCE: &str = "Собака видит дом.";

/// The first word written `form`.
fn at(analysis: &DependencyAnalysis, form: &str) -> usize {
    analysis
        .words
        .iter()
        .position(|word| word.form == form)
        .unwrap_or_else(|| {
            panic!(
                "{form:?} is not a word of {:?}",
                analysis
                    .words
                    .iter()
                    .map(|word| word.form.as_str())
                    .collect::<Vec<_>>()
            )
        })
}

/// The relation of the word written `form`, and its head.
fn role(analysis: &DependencyAnalysis, form: &str) -> (UniversalRelation, Option<String>) {
    let word = &analysis.words[at(analysis, form)];
    (
        word.relation.relation,
        word.head.map(|head| analysis.words[head].form.clone()),
    )
}

#[test]
fn the_russian_seed_reads_and_writes_a_sentence() {
    let mut catalog = Catalog::seed_russian();
    // Strip the dative inflection of `дом` in this local catalog to verify that
    // a missing case is reported rather than substituted with nominative `дом`.
    if let Some(house) = catalog.lexicon.iter_mut().find(|l| l.headword == "дом") {
        house.inflections.retain(|infl| {
            !infl.features.iter().any(|f| {
                f.name == uast_core::FeatureName::CASE
                    && f.values.iter().any(|v| v.as_str() == "Dat")
            })
        });
    }
    let profile = LanguageProfile::russian();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse(SENTENCE, &russian())
        .expect("it reads");
    analysis.check().expect("a tree");
    // The subject, then the verb, then the object: Russian is subject-first
    // and puts its object after the verb.
    assert_eq!(
        analysis
            .words
            .iter()
            .map(|word| word.form.as_str())
            .collect::<Vec<_>>(),
        ["Собака", "видит", "дом", "."]
    );
    assert_eq!(
        role(&analysis, "Собака"),
        (UniversalRelation::Nsubj, Some("видит".to_string()))
    );
    assert_eq!(
        role(&analysis, "дом"),
        (UniversalRelation::Obj, Some("видит".to_string()))
    );
    // The object's case is the accusative its role asks for, not the
    // nominative its spelling also spells.
    assert!(
        analysis.words[at(&analysis, "дом")]
            .features
            .iter()
            .any(|f| f.name.as_str() == "Case" && f.values.iter().any(|v| v.as_str() == "Acc")),
        "дом is the accusative object: {:?}",
        analysis.words[at(&analysis, "дом")].features
    );
    let written = Realizer::new(&catalog)
        .realize(&analysis, &russian(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
}

/// What the profile states about Russian, pinned so that changing it is a
/// deliberate edit: subject-first, not verb-second, with no suffix rule (the
/// plural and the cases change the stem, so only the lexicon writes them).
#[test]
fn the_russian_profile_states_what_russian_does() {
    let profile = LanguageProfile::russian();
    assert_eq!(profile.clause_order, ClauseOrder::SubjectFirst);
    assert!(!profile.order.verb_second);
    assert!(profile.suffixes.is_empty());
    assert!(
        profile
            .agreement
            .marked
            .iter()
            .any(|name| name.as_str() == "Case")
    );
    // Russian has no article, so nothing agrees through a determiner the
    // language does not write -- but a determiner it does have (этот) agrees.
    assert!(
        profile
            .case
            .iter()
            .any(|(relation, _)| *relation == UniversalRelation::Nsubj)
    );
}

/// Cyrillic is written by many languages, so the script alone does not name
/// one: Russian prose read with the built-in catalog (which holds no Russian
/// headwords) is *undetermined* rather than Russian, and Ukrainian is not
/// Russian either. A catalog that lists Russian's words makes the difference,
/// which is what `Catalog::seed_russian` is for.
#[test]
fn cyrillic_alone_does_not_name_russian() {
    use uast_natural_language::DiscourseParser;
    let catalog = Catalog::builtin();
    let russian_tag: LanguageTag = "ru".parse().expect("a tag");
    for text in ["Собака видит дом.", "Зберегти зміни"] {
        let tree = DiscourseParser::parse_detected_with(catalog, text).expect("it parses");
        assert_ne!(
            tree.natural_language().expect("a tag"),
            Some(russian_tag.clone()),
            "{text}: Cyrillic is shared, so it is no evidence of Russian"
        );
    }
    // With Russian's own words, the lexicon decides.
    let seeded = Catalog::seed_russian();
    let tree =
        DiscourseParser::parse_detected_with(&seeded, "Собака видит дом.").expect("it parses");
    assert_eq!(
        tree.natural_language().expect("a tag"),
        Some(russian_tag),
        "Russian's own words name Russian"
    );
}

/// Russian writes a present-tense nominal predicate with no verb at all:
/// «Книга большая» is *the book is big*, and `большая` is the clause's root
/// with `Книга` its subject. A reader that looks for a verb finds none here,
/// which is why the profile states that the predicate may be bare.
#[test]
fn a_clause_with_no_verb_reads_and_writes() {
    let mut catalog = Catalog::seed_russian();
    // Strip the dative inflection of `дом` in this local catalog to verify that
    // a missing case is reported rather than substituted with nominative `дом`.
    if let Some(house) = catalog.lexicon.iter_mut().find(|l| l.headword == "дом") {
        house.inflections.retain(|infl| {
            !infl.features.iter().any(|f| {
                f.name == uast_core::FeatureName::CASE
                    && f.values.iter().any(|v| v.as_str() == "Dat")
            })
        });
    }
    let profile = LanguageProfile::russian();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse("Книга большая.", &russian())
        .expect("a bare predicate is a clause");
    analysis.check().expect("a tree");
    let adjective = at(&analysis, "большая");
    assert_eq!(
        analysis.words[adjective].head, None,
        "the predicate is the root"
    );
    assert_eq!(
        role(&analysis, "Книга"),
        (UniversalRelation::Nsubj, Some("большая".to_string()))
    );
    for (name, value) in [("Gender", "Fem"), ("Number", "Sing"), ("Case", "Nom")] {
        assert!(
            analysis.words[adjective].features.iter().any(|feature| {
                feature.name.as_str() == name
                    && feature
                        .values
                        .iter()
                        .any(|candidate| candidate.as_str() == value)
            }),
            "{name}={value} is retained: {:?}",
            analysis.words[adjective].features
        );
    }
    assert!(
        Chunker::new(&catalog, &profile)
            .analyse("Дом большая.", &russian())
            .is_err(),
        "a predicate adjective with conflicting gender is rejected"
    );
    Chunker::new(&catalog, &profile)
        .analyse("Дом большой.", &russian())
        .expect("nominative case resolves the homographic subject reading");
    let written = Realizer::new(&catalog)
        .realize(&analysis, &russian(), &profile)
        .expect("it writes");
    assert_eq!(written.text, "Книга большая.");
}

#[test]
fn a_copular_russian_predicate_can_be_instrumental() {
    let mut catalog = Catalog::seed_russian();
    catalog
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "большой")
        .expect("the adjective")
        .inflections
        .push(Inflection {
            form: "большой".to_string(),
            features: ["Gender=Fem", "Number=Sing", "Case=Gen,Ins"]
                .map(|feature| feature.parse().unwrap())
                .into(),
            dialect: None,
        });
    catalog.lexicon.push(Lexeme {
        headword: "быть".to_string(),
        language: russian(),
        upos: Some(UPos::Aux),
        inflections: vec![Inflection {
            form: "была".to_string(),
            features: ["Number=Sing", "Tense=Past"]
                .map(|feature| feature.parse().unwrap())
                .into(),
            dialect: None,
        }],
        ..Lexeme::default()
    });
    let profile = LanguageProfile::russian();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse("Книга была большой.", &russian())
        .expect("a predicate after an explicit copula can be instrumental");
    let adjective = &analysis.words[at(&analysis, "большой")];
    assert!(
        adjective.features.contains(&"Case=Ins".parse().unwrap()),
        "{:?}",
        adjective.features
    );
    assert_eq!(
        Realizer::new(&catalog)
            .realize(&analysis, &russian(), &profile)
            .expect("it writes")
            .text,
        "Книга была большой."
    );
}

#[test]
fn a_copular_predicate_filters_invalid_and_ambiguous_cases() {
    let mut catalog = Catalog::seed_russian();
    catalog
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "большой")
        .expect("the adjective")
        .inflections
        .extend([
            Inflection {
                form: "большой".to_string(),
                features: ["Gender=Fem", "Number=Sing", "Case=Gen"]
                    .map(|feature| feature.parse().unwrap())
                    .into(),
                dialect: None,
            },
            Inflection {
                form: "большой".to_string(),
                features: ["Gender=Fem", "Number=Sing", "Case=Ins"]
                    .map(|feature| feature.parse().unwrap())
                    .into(),
                dialect: None,
            },
        ]);
    catalog.lexicon.push(Lexeme {
        headword: "быть".to_string(),
        language: russian(),
        upos: Some(UPos::Aux),
        inflections: vec![Inflection {
            form: "была".to_string(),
            features: ["Number=Sing", "Tense=Past"]
                .map(|feature| feature.parse().unwrap())
                .into(),
            dialect: None,
        }],
        ..Lexeme::default()
    });
    let analysis = Chunker::new(&catalog, &LanguageProfile::russian())
        .analyse("Книга была большой.", &russian())
        .expect("the instrumental reading is licensed");
    assert!(
        analysis.words[at(&analysis, "большой")]
            .features
            .contains(&"Case=Ins".parse().unwrap()),
        "{:?}",
        analysis.words[at(&analysis, "большой")].features
    );

    let mut ambiguous_case = catalog.clone();
    ambiguous_case
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "большой")
        .expect("the adjective")
        .inflections
        .push(Inflection {
            form: "большой".to_string(),
            features: ["Gender=Fem", "Number=Sing", "Case=Nom"]
                .map(|feature| feature.parse().unwrap())
                .into(),
            dialect: None,
        });
    let analysis = Chunker::new(&ambiguous_case, &LanguageProfile::russian())
        .analyse("Книга была большой.", &russian())
        .expect("the remaining copular case ambiguity is retained");
    assert!(
        !analysis.words[at(&analysis, "большой")]
            .features
            .iter()
            .any(|feature| feature.name.as_str() == "Case"),
        "{:?}",
        analysis.words[at(&analysis, "большой")].features
    );

    let mut accusative_only = Catalog::seed_russian();
    accusative_only
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "большой")
        .expect("the adjective")
        .inflections
        .push(Inflection {
            form: "большую".to_string(),
            features: ["Gender=Fem", "Number=Sing", "Case=Acc"]
                .map(|feature| feature.parse().unwrap())
                .into(),
            dialect: None,
        });
    accusative_only.lexicon.push(Lexeme {
        headword: "быть".to_string(),
        language: russian(),
        upos: Some(UPos::Aux),
        inflections: vec![Inflection {
            form: "была".to_string(),
            features: ["Number=Sing", "Tense=Past"]
                .map(|feature| feature.parse().unwrap())
                .into(),
            dialect: None,
        }],
        ..Lexeme::default()
    });
    assert!(
        Chunker::new(&accusative_only, &LanguageProfile::russian())
            .analyse("Книга была большую.", &russian())
            .is_err(),
        "an accusative-only predicate must not follow an explicit copula"
    );
}

#[test]
fn plural_predicates_need_no_gender_when_the_form_does_not_distinguish_it() {
    let mut catalog = Catalog::seed_russian();
    catalog.lexicon.push(Lexeme {
        headword: "они".to_string(),
        language: russian(),
        upos: Some(UPos::Pron),
        inflections: vec![Inflection {
            form: "они".to_string(),
            features: ["Number=Plur", "Case=Nom"]
                .map(|feature| feature.parse().unwrap())
                .into(),
            dialect: None,
        }],
        ..Lexeme::default()
    });
    catalog.lexicon.push(Lexeme {
        headword: "готовый".to_string(),
        language: russian(),
        upos: Some(UPos::Adj),
        inflections: vec![Inflection {
            form: "готовы".to_string(),
            features: ["Number=Plur"]
                .map(|feature| feature.parse().unwrap())
                .into(),
            dialect: None,
        }],
        ..Lexeme::default()
    });
    let analysis = DependencyAnalysis::from_conllu(
        "1\tОни\tони\tPRON\t_\tCase=Nom|Number=Plur\t2\tnsubj\t_\t_\n\
         2\tготовы\tготовый\tADJ\t_\tNumber=Plur\t0\troot\t_\t_\n\
         3\t.\t.\tPUNCT\t_\t_\t2\tpunct\t_\t_\n",
    )
    .expect("an annotated dependency tree");
    assert_eq!(
        Realizer::new(&catalog)
            .realize(&analysis, &russian(), &LanguageProfile::russian())
            .expect("plural forms do not require a gender distinction")
            .text,
        "Они готовы."
    );
}

/// A case the lexicon has no form for is reported, not replaced by the form it
/// does have. «Дом» has a nominative and an accusative and no dative, so a
/// dative object cannot be written -- and writing «дом» there would say
/// something the sentence does not.
#[test]
fn a_missing_case_is_reported_rather_than_substituted() {
    use uast_core::DependencyAnalysis;
    let mut catalog = Catalog::seed_russian();
    // Strip the dative inflection of `дом` in this local catalog to verify that
    // a missing case is reported rather than substituted with nominative `дом`.
    if let Some(house) = catalog.lexicon.iter_mut().find(|l| l.headword == "дом") {
        house.inflections.retain(|infl| {
            !infl.features.iter().any(|f| {
                f.name == uast_core::FeatureName::CASE
                    && f.values.iter().any(|v| v.as_str() == "Dat")
            })
        });
    }
    let profile = LanguageProfile::russian();
    let analysis = DependencyAnalysis::from_conllu(
        "1\tсобака\tсобака\tNOUN\t_\tNumber=Sing\t2\tnsubj\t_\t_\n\
         2\tвидеть\tвидеть\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n\
         3\tдом\tдом\tNOUN\t_\tNumber=Sing\t2\tiobj\t_\t_\n",
    )
    .expect("an analysis");
    let written = Realizer::new(&catalog).realize(&analysis, &russian(), &profile);
    assert!(
        written.is_err(),
        "the dative of дом is not in the lexicon: {:?}",
        written.map(|r| r.text)
    );
    // Its accusative is, and that is written -- and is the accusative.
    let analysis = DependencyAnalysis::from_conllu(
        "1\tсобака\tсобака\tNOUN\t_\tNumber=Sing\t2\tnsubj\t_\t_\n\
         2\tвидеть\tвидеть\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n\
         3\tкнига\tкнига\tNOUN\t_\tNumber=Sing\t2\tobj\t_\t_\n",
    )
    .expect("an analysis");
    let written = Realizer::new(&catalog)
        .realize(&analysis, &russian(), &profile)
        .expect("the accusative is in the lexicon");
    assert!(
        written.text.contains("книгу"),
        "the accusative form is written: {:?}",
        written.text
    );
}
