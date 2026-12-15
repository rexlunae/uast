//! Verb agreement with the subject, which English marks and the profile has to
//! say so for.
//!
//! English writes *the dog is* and *the dogs are*: one lemma, two forms, the
//! number of the verb following the number of its subject. The lexicon already
//! records both forms of `be`; what decides which one is written is whether the
//! profile names the subject as a source of agreement. It did not, so a plural
//! subject was written with a singular verb and nothing reported it.
//!
//! Agreement is not decoration. A clause whose verb has the wrong number reads
//! as wrong English while looking fluent, which is harder to notice than a
//! sentence the writer refused to produce.

use uast_core::{DependencyAnalysis, LanguageTag, Lexeme, UPos};
use uast_natural_language::{Catalog, LanguageProfile, Realizer};

fn english() -> LanguageTag {
    "en".parse().expect("a language tag")
}

#[test]
fn a_plural_subject_gives_the_verb_its_plural_form() {
    // One lemma, two forms, the number of the verb following the number of its
    // subject. The lexicon already holds both; what decides between them is the
    // profile naming the subject as a source of agreement.
    let mut catalog = Catalog::seed_english();
    catalog.lexicon.push(Lexeme {
        headword: "wag".to_string(),
        language: english(),
        upos: Some(UPos::Verb),
        inflections: vec![
            uast_core::Inflection {
                form: "wags".to_string(),
                features: vec![
                    "Number=Sing".parse().expect("a UD feature"),
                    "Tense=Pres".parse().expect("a UD feature"),
                ],
                dialect: None,
            },
            uast_core::Inflection {
                form: "wag".to_string(),
                features: vec![
                    "Number=Plur".parse().expect("a UD feature"),
                    "Tense=Pres".parse().expect("a UD feature"),
                ],
                dialect: None,
            },
        ],
        ..Lexeme::default()
    });
    let profile = LanguageProfile::english();
    let clause = |number: &str| {
        DependencyAnalysis::from_conllu(&format!(
            "1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
             2\tdog\tdog\tNOUN\t_\tNumber={number}\t3\tnsubj\t_\t_\n\
             3\twags\twag\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n"
        ))
        .expect("an analysis")
    };
    let singular = Realizer::new(&catalog)
        .realize(&clause("Sing"), &english(), &profile)
        .expect("the singular is in the lexicon");
    assert!(
        singular.text.to_lowercase().contains("wags"),
        "a singular subject takes the singular verb: {:?}",
        singular.text
    );
    let plural = Realizer::new(&catalog)
        .realize(&clause("Plur"), &english(), &profile)
        .expect("the plural is in the lexicon");
    assert!(
        !plural.text.to_lowercase().contains("wags"),
        "a plural subject must not take the singular verb: {:?}",
        plural.text
    );
}

#[test]
fn the_profile_names_the_subject_as_a_source_of_agreement() {
    // The rule the rest of this file depends on. Asserted directly so that a
    // profile edited later cannot quietly stop the verb agreeing.
    let profile = LanguageProfile::english();
    assert!(
        profile
            .agreement
            .from_dependent
            .contains(&(uast_core::UniversalRelation::Nsubj, UPos::Verb)),
        "{:?}",
        profile.agreement.from_dependent
    );
    assert!(
        profile
            .agreement
            .from_dependent
            .contains(&(uast_core::UniversalRelation::Nsubj, UPos::Aux)),
        "a copula is tagged AUX, not VERB, so both must be named: {:?}",
        profile.agreement.from_dependent
    );
    assert!(
        profile
            .agreement
            .marked
            .iter()
            .any(|name| name.as_str() == "Number"),
        "the category must be marked before a source of it matters"
    );
}

/// The seed's English catalogue, which lists `sit` as a headword and `sat` as
/// its only inflection.
fn seed() -> Catalog {
    Catalog::seed_english()
}

#[test]
fn agreement_does_not_rewrite_a_present_verb_as_a_past_one() {
    // `sit` is a headword with no features, and `sat` is the only form the seed
    // lists. Copying the subject's number used to make `sat` look compatible,
    // because its missing number counted as agreement and nothing asked for a
    // tense -- so a present-tense clause came back in the past tense with no
    // error at all.
    let profile = LanguageProfile::english();
    let catalog = seed();
    let chunker = uast_natural_language::Chunker::new(&catalog, &profile);
    let analysis = chunker
        .analyse("The cat and the dog sit.", &english())
        .expect("a readable clause");
    let realized = Realizer::new(&catalog)
        .realize(&analysis, &english(), &profile)
        .expect("written");
    assert!(
        realized.text.to_lowercase().contains("sit"),
        "the tense the tree left open must not be filled in: {:?}",
        realized.text
    );
    assert!(
        !realized.text.to_lowercase().contains("sat"),
        "the present must not be written as the past: {:?}",
        realized.text
    );
}

/// A copular clause as UD annotates one: the subject `nsubj` and the copula
/// `cop` both attach to the *predicate*, not to each other, so the copula has
/// no dependents and the subject is a sister of it rather than a child.
fn copular_clause(
    subject: &str,
    lemma: &str,
    subject_number: &str,
    copula: &str,
) -> DependencyAnalysis {
    DependencyAnalysis::from_conllu(&format!(
        "1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
         2\t{subject}\t{lemma}\tNOUN\t_\tNumber={subject_number}\t4\tnsubj\t_\t_\n\
         3\t{copula}\tbe\tAUX\t_\tTense=Pres\t4\tcop\t_\t_\n\
         4\twhite\twhite\tADJ\t_\tNumber={subject_number}\t0\troot\t_\t_\n"
    ))
    .expect("an analysis")
}

/// `agreement.of_dependents` scans the words whose `head` is the word at
/// `at`, and in a copular clause the copula heads nothing: the subject hangs
/// from the predicate. Measured here so that a change to that contract is
/// noticed, and so the reason the realizer needs a copula case is written
/// down rather than inferred.
#[test]
fn the_copula_has_no_dependent_to_agree_with() {
    let profile = LanguageProfile::english();
    let analysis = copular_clause("dogs", "dog", "Plur", "are");
    assert!(
        analysis.dependents(2).next().is_none(),
        "UD attaches the subject and the copula to the predicate"
    );
    assert!(
        profile.agreement.of_dependents(2, &analysis).is_empty(),
        "the generic rule finds the subject only when it hangs from the word"
    );
}

#[test]
fn a_plural_subject_gives_a_copular_clause_the_plural_copula() {
    // *The dogs are white*: the copula's subject is its head's `nsubj`, not its
    // own dependent, so it was written *The dogs is white*.
    let realized = Realizer::new(&seed())
        .realize(
            &copular_clause("dogs", "dog", "Plur", "are"),
            &english(),
            &LanguageProfile::english(),
        )
        .expect("the plural copula is in the lexicon");
    assert_eq!(realized.text, "The dogs are white");
    assert!(
        !realized.text.to_lowercase().contains(" is "),
        "a plural subject must not take the singular copula: {:?}",
        realized.text
    );
}

#[test]
fn a_singular_subject_gives_a_copular_clause_the_singular_copula() {
    // The other half of the same rule: agreement must not pluralize a
    // singular subject's copula either.
    let realized = Realizer::new(&seed())
        .realize(
            &copular_clause("dog", "dog", "Sing", "is"),
            &english(),
            &LanguageProfile::english(),
        )
        .expect("the singular copula is in the lexicon");
    assert_eq!(realized.text, "The dog is white");
}

#[test]
fn explicit_subject_number_overrides_a_stale_copula_spelling() {
    let realized = Realizer::new(&seed())
        .realize(
            &copular_clause("dogs", "dog", "Plur", "is"),
            &english(),
            &LanguageProfile::english(),
        )
        .expect("the explicit plural subject decides copula agreement");
    assert_eq!(realized.text, "The dogs are white");
}

#[test]
fn subject_number_from_its_article_and_lexical_form_resolves_a_copula() {
    let french: LanguageTag = "fr".parse().expect("a tag");
    let analysis = DependencyAnalysis::from_conllu(
        "1\tLa\tle\tDET\t_\tGender=Fem|Number=Sing\t2\tdet\t_\t_\n\
         2\tmaison\tmaison\tNOUN\t_\t_\t4\tnsubj\t_\t_\n\
         3\têtre\têtre\tAUX\t_\tTense=Pres\t4\tcop\t_\t_\n\
         4\tgrande\tgrand\tADJ\t_\t_\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let realized = Realizer::new(&Catalog::seed_french())
        .realize(&analysis, &french, &LanguageProfile::french())
        .expect("the subject phrase establishes singular");
    assert_eq!(realized.text, "La maison est grande");
}

#[test]
fn invariant_second_person_copula_is_not_ambiguous() {
    let language = english();
    let inflections = [
        ("is", "Number=Sing|Person=3|Tense=Pres"),
        ("are", "Number=Sing|Person=2|Tense=Pres"),
        ("are", "Number=Plur|Person=2|Tense=Pres"),
    ]
    .map(|(form, features)| uast_core::Inflection {
        form: form.to_string(),
        features: features
            .split('|')
            .map(|feature| feature.parse().expect("a UD feature"))
            .collect(),
        dialect: None,
    })
    .into();
    let ready = ["Number=Sing", "Number=Plur"]
        .map(|feature| uast_core::Inflection {
            form: "ready".to_string(),
            features: vec![feature.parse().expect("a UD feature")],
            dialect: None,
        })
        .into();
    let catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![
            Lexeme {
                headword: "be".to_string(),
                language: language.clone(),
                upos: Some(UPos::Aux),
                inflections,
                ..Lexeme::default()
            },
            Lexeme {
                headword: "ready".to_string(),
                language: language.clone(),
                upos: Some(UPos::Adj),
                inflections: ready,
                ..Lexeme::default()
            },
            Lexeme {
                headword: "you".to_string(),
                language: language.clone(),
                upos: Some(UPos::Pron),
                ..Lexeme::default()
            },
        ],
    };
    let analysis = DependencyAnalysis::from_conllu(
        "1\tYou\tyou\tPRON\t_\t_\t3\tnsubj\t_\t_\n\
         2\tare\tbe\tAUX\t_\tPerson=2|Tense=Pres\t3\tcop\t_\t_\n\
         3\tready\tready\tADJ\t_\t_\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let realized = Realizer::new(&catalog)
        .realize(&analysis, &language, &LanguageProfile::english())
        .expect("both second-person numbers share the same spelling");
    assert_eq!(realized.text, "You are ready");
}

#[test]
fn an_infinitive_after_a_modal_takes_no_number() {
    // `The dog sit` read as an infinitive: the verb heads the clause and the
    // it, so agreement reached it and made it plural. The plural then licensed
    // English's noun plural suffix, and a verb was written as a noun: *Dogs can
    // sits*. A non-finite form has no number to agree in, so the missing
    // infinitive is reported instead.
    let analysis = DependencyAnalysis::from_conllu(
        "1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
         2\tdog\tdog\tNOUN\t_\tNumber=Plur\t3\tnsubj\t_\t_\n\
         3\tsit\tsit\tVERB\t_\tVerbForm=Inf\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let written =
        Realizer::new(&seed()).realize(&analysis, &english(), &LanguageProfile::english());
    match written {
        Ok(realized) => assert!(
            !realized.text.to_lowercase().contains("sits"),
            "a plural suffix must not be written on a verb: {:?}",
            realized.text
        ),
        Err(error) => assert!(
            error.to_string().contains("VerbForm=Inf"),
            "the missing infinitive is named: {error}"
        ),
    }
}

#[test]
fn a_past_copula_the_seed_lacks_is_reported_not_invented() {
    // `The dogs were white`: the seed lists `be` as `is`/`are` and nothing in
    // the past. Copula agreement adds `Number=Plur` from the subject, and
    // English's noun plural rule answers that alone -- so the realizer once
    // wrote *bes*, a word that does not exist. A rule may write only what the
    // word itself asked for; the missing past form is reported instead.
    let analysis = DependencyAnalysis::from_conllu(
        "1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
         2\tdogs\tdog\tNOUN\t_\tNumber=Plur\t4\tnsubj\t_\t_\n\
         3\twere\tbe\tAUX\t_\tTense=Past\t4\tcop\t_\t_\n\
         4\twhite\twhite\tADJ\t_\tNumber=Plur\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let written =
        Realizer::new(&seed()).realize(&analysis, &english(), &LanguageProfile::english());
    match written {
        Ok(realized) => assert!(
            !realized.text.to_lowercase().contains("bes"),
            "a word that does not exist was invented: {:?}",
            realized.text
        ),
        Err(error) => assert!(
            error.to_string().contains("be"),
            "the missing past form is named: {error}"
        ),
    }
}

#[test]
fn a_noun_plural_rule_does_not_write_a_verb() {
    // The rules are a profile's, and before they named a part of speech any
    // rule whose features matched answered any word. English's noun plural
    // rule answers `Number=Plur` alone, so a *verb* inheriting its subject's
    // number was written with it: `The dogs wags`, and a copula `be` asked for
    // a plural took the same path to *bes*, a word English does not have. A
    // rule writes only the classes it names, so the verb has no plural and the
    // missing form is reported.
    let mut catalog = Catalog::seed_english();
    catalog.lexicon.push(Lexeme {
        headword: "wag".to_string(),
        language: english(),
        upos: Some(UPos::Verb),
        // No forms: the rules are all this word would have.
        inflections: Vec::new(),
        ..Lexeme::default()
    });
    let analysis = DependencyAnalysis::from_conllu(
        "1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
         2\tdogs\tdog\tNOUN\t_\tNumber=Plur\t3\tnsubj\t_\t_\n\
         3\twag\twag\tVERB\t_\tNumber=Plur\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let written =
        Realizer::new(&catalog).realize(&analysis, &english(), &LanguageProfile::english());
    match written {
        Ok(realized) => assert!(
            !realized.text.contains("wags") && !realized.text.contains("bes"),
            "a noun rule wrote a verb: {:?}",
            realized.text
        ),
        Err(error) => assert!(
            error.to_string().contains("wag"),
            "the verb's missing plural is named: {error}"
        ),
    }
}

#[test]
fn an_adjective_inherits_the_plural_its_noun_carries() {
    // `Las casas verdes`: the noun `casa` is plural, and the adjective agreeing
    // with it takes that number. Scoping the rules by class must not stop this
    // -- the Spanish plural rule is a noun's *and* an adjective's, because the
    // two agree -- and *verde* beside a plural noun is the wrong word.
    let spanish: LanguageTag = "es".parse().expect("a tag");
    let analysis = DependencyAnalysis::from_conllu(
        "1\tLas\tel\tDET\t_\tGender=Fem|Number=Plur\t2\tdet\t_\t_\n\
         2\tcasas\tcasa\tNOUN\t_\tGender=Fem|Number=Plur\t0\troot\t_\t_\n\
         3\tverdes\tverde\tADJ\t_\tGender=Fem\t2\tamod\t_\t_\n",
    )
    .expect("an analysis");
    let realized = Realizer::new(&Catalog::seed_spanish())
        .realize(&analysis, &spanish, &LanguageProfile::spanish())
        .expect("written");
    assert_eq!(realized.text, "Las casas verdes");
}

#[test]
fn an_adjective_inherits_a_plural_found_only_in_the_subject_lexicon() {
    let spanish: LanguageTag = "es".parse().expect("a tag");
    let mut catalog = Catalog::seed_spanish();
    catalog.lexicon.push(Lexeme {
        headword: "gafas".to_string(),
        language: spanish.clone(),
        upos: Some(UPos::Noun),
        inflections: vec![uast_core::Inflection {
            form: "gafas".to_string(),
            features: ["Gender=Fem", "Number=Plur"]
                .map(|feature| feature.parse().expect("a UD feature"))
                .into(),
            dialect: None,
        }],
        ..Lexeme::default()
    });
    let analysis = DependencyAnalysis::from_conllu(
        "1\tgafas\tgafas\tNOUN\t_\t_\t0\troot\t_\t_\n\
         2\tverde\tverde\tADJ\t_\t_\t1\tamod\t_\t_\n",
    )
    .expect("an analysis without subject number");
    let realized = Realizer::new(&catalog)
        .realize(&analysis, &spanish, &LanguageProfile::spanish())
        .expect("the subject lexicon supplies plural agreement");
    assert_eq!(realized.text, "Gafas verdes");
}

#[test]
fn an_invariant_predicate_does_not_need_a_subject_lemma() {
    let spanish = "es".parse().expect("a tag");
    let analysis = DependencyAnalysis::from_conllu(
        "1\tMadrid\t_\tPROPN\t_\tNumber=Sing\t3\tnsubj\t_\t_\n\
         2\tes\tser\tAUX\t_\t_\t3\tcop\t_\t_\n\
         3\tverde\tverde\tADJ\t_\tNumber=Sing\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let realized = Realizer::new(&Catalog::seed_spanish())
        .realize(&analysis, &spanish, &LanguageProfile::spanish())
        .expect("the invariant adjective does not need lexical evidence");
    assert_eq!(realized.text, "Madrid es verde");
}

#[test]
fn an_invariant_predicate_is_not_confused_by_subject_suffixes() {
    let french: LanguageTag = "fr".parse().expect("a tag");
    let mut catalog = Catalog::seed_french();
    catalog.lexicon.extend([
        Lexeme {
            headword: "tapis".to_string(),
            language: french.clone(),
            upos: Some(UPos::Noun),
            inflections: [("tapis", "Number=Sing"), ("tapis", "Number=Plur")]
                .map(|(form, feature)| uast_core::Inflection {
                    form: form.to_string(),
                    features: vec![feature.parse().expect("a feature")],
                    dialect: None,
                })
                .into(),
            ..Lexeme::default()
        },
        Lexeme {
            headword: "gris".to_string(),
            language: french.clone(),
            upos: Some(UPos::Adj),
            inflections: ["Gender=Masc|Number=Sing", "Gender=Masc|Number=Plur"]
                .map(|features| uast_core::Inflection {
                    form: "gris".to_string(),
                    features: features
                        .split('|')
                        .map(|feature| feature.parse().expect("a feature"))
                        .collect(),
                    dialect: None,
                })
                .into(),
            ..Lexeme::default()
        },
    ]);
    let analysis = DependencyAnalysis::from_conllu(
        "1\tLes\tle\tDET\t_\tNumber=Plur\t2\tdet\t_\t_\n\
         2\ttapis\ttapis\tNOUN\t_\t_\t4\tnsubj\t_\t_\n\
         3\tsont\têtre\tAUX\t_\t_\t4\tcop\t_\t_\n\
         4\tgris\tgris\tADJ\t_\t_\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let realized = Realizer::new(&catalog)
        .realize(&analysis, &french, &LanguageProfile::french())
        .expect("the surface form of the copula resolves the subject's number");
    assert_eq!(realized.text, "Les tapis sont gris");
}

#[test]
fn a_plural_copula_supplies_number_when_the_subject_does_not() {
    let spanish = "es".parse().expect("a tag");
    let analysis = DependencyAnalysis::from_conllu(
        "1\tLos\tel\tDET\t_\tNumber=Plur\t2\tdet\t_\t_\n\
         2\tAndes\t_\tPROPN\t_\t_\t4\tnsubj\t_\t_\n\
         3\tson\tser\tAUX\t_\t_\t4\tcop\t_\t_\n\
         4\tverde\tverde\tADJ\t_\t_\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let realized = Realizer::new(&Catalog::seed_spanish())
        .realize(&analysis, &spanish, &LanguageProfile::spanish())
        .expect("the copula supplies plural agreement");
    assert_eq!(realized.text, "Los Andes son verdes");
}

#[test]
fn a_copula_without_reliable_number_evidence_is_not_defaulted() {
    let french = "fr".parse().expect("a tag");
    let analysis = DependencyAnalysis::from_conllu(
        "1\ttapis\t_\tNOUN\t_\t_\t3\tnsubj\t_\t_\n\
         2\t?\têtre\tAUX\t_\t_\t3\tcop\t_\t_\n\
         3\tgris\tgris\tADJ\t_\t_\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let error = Realizer::new(&Catalog::seed_french())
        .realize(&analysis, &french, &LanguageProfile::french())
        .expect_err("the number-changing copula cannot be safely defaulted");
    assert!(
        error
            .to_string()
            .contains("cannot determine the number of copula")
    );
}

#[test]
fn a_copula_takes_only_the_categories_its_own_paradigm_marks() {
    // Spanish's `ser` is `es`/`son` and carries no gender, though the language
    // inflects adjectives and determiners for it. Copying a subject's gender
    // asked the copula for a form it has no way to make, and it fell back to
    // the bare headword: `La casa ser grande`.
    let spanish = "es".parse().expect("a tag");
    let analysis = DependencyAnalysis::from_conllu(
        "1\tLa\tel\tDET\t_\t_\t2\tdet\t_\t_\n\
         2\tcasa\tcasa\tNOUN\t_\tGender=Fem|Number=Sing\t4\tnsubj\t_\t_\n\
         3\tes\tser\tAUX\t_\t_\t4\tcop\t_\t_\n\
         4\tgrande\tgrande\tADJ\t_\tGender=Fem|Number=Sing\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let realized = Realizer::new(&Catalog::seed_spanish())
        .realize(&analysis, &spanish, &LanguageProfile::spanish())
        .expect("written");
    assert_eq!(realized.text, "La casa es grande");
}

#[test]
fn a_proper_name_takes_the_regular_plural() {
    // A treebank that has seen a name only in the singular still has to write
    // its plural: the Smiths. The stem-changing noun rules stay common-noun
    // only, so a name ending in y is Kennedys and not Kennedies.
    let smith = Lexeme {
        headword: "Smith".to_string(),
        language: english(),
        upos: Some(UPos::Propn),
        inflections: vec![uast_core::Inflection {
            form: "Smith".to_string(),
            features: vec!["Number=Sing".parse().expect("a UD feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    };
    let kennedy = Lexeme {
        headword: "Kennedy".to_string(),
        language: english(),
        upos: Some(UPos::Propn),
        inflections: vec![uast_core::Inflection {
            form: "Kennedy".to_string(),
            features: vec!["Number=Sing".parse().expect("a UD feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    };
    let jones = Lexeme {
        headword: "Jones".to_string(),
        language: english(),
        upos: Some(UPos::Propn),
        inflections: vec![uast_core::Inflection {
            form: "Jones".to_string(),
            features: vec!["Number=Sing".parse().expect("a UD feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    };
    let catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![smith, kennedy, jones],
    };
    let plural = |lemma: &str, form: &str| {
        let block = format!("1\t{form}\t{lemma}\tPROPN\t_\tNumber=Plur\t0\troot\t_\t_\n");
        let analysis = DependencyAnalysis::from_conllu(&block).expect("an analysis");
        Realizer::new(&catalog)
            .realize(&analysis, &english(), &LanguageProfile::english())
            .expect("written")
            .text
    };
    assert_eq!(plural("Smith", "Smiths"), "Smiths");
    assert_eq!(plural("Kennedy", "Kennedys"), "Kennedys");
    // A sibilant name takes `-es`, as a sibilant noun does.
    assert_eq!(plural("Jones", "Joneses"), "Joneses");
}

#[test]
fn a_combined_case_covering_two_requests_does_not_panic() {
    // German writes one nominative and accusative plural, recorded as
    // Case=Acc,Nom. A word can then carry both the combined case and one of its
    // values at once, so two requests are covered by one listed feature.
    // Ranking forms by the difference underflowed here and panicked.
    let haus = Lexeme {
        headword: "Haus".to_string(),
        language: "de".parse().expect("a tag"),
        inflections: vec![uast_core::Inflection {
            form: "Häuser".to_string(),
            features: vec![
                "Number=Plur".parse().expect("a UD feature"),
                "Case=Acc,Nom".parse().expect("a UD feature"),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    };
    let requested: Vec<uast_core::Feature> = ["Number=Plur", "Case=Acc,Nom", "Case=Nom"]
        .iter()
        .map(|feature| feature.parse().expect("a UD feature"))
        .collect();
    assert_eq!(haus.form(&requested), Some("Häuser"));
}

#[test]
fn a_recorded_irregular_plural_is_not_replaced_by_a_regular_one() {
    // German writes one nominative and accusative plural, recorded as
    // Case=Acc,Nom. A request for the nominative is answered by that form; a
    // regular rule would say Hause, which is not the plural of Haus.
    let german: LanguageTag = "de".parse().expect("a tag");
    let haus = Lexeme {
        headword: "Haus".to_string(),
        language: german.clone(),
        upos: Some(UPos::Noun),
        inflections: vec![uast_core::Inflection {
            form: "Häuser".to_string(),
            features: vec![
                "Number=Plur".parse().expect("a UD feature"),
                "Case=Acc,Nom".parse().expect("a UD feature"),
            ],
            dialect: None,
        }],
        ..Lexeme::default()
    };
    let catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![haus],
    };
    let analysis = DependencyAnalysis::from_conllu(
        "1\tHäuser\tHaus\tNOUN\t_\tNumber=Plur|Case=Nom\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let realized = Realizer::new(&catalog)
        .realize(&analysis, &german, &LanguageProfile::german())
        .expect("written");
    assert_eq!(realized.text, "Häuser");
}

#[test]
fn a_verb_keeps_the_features_one_form_needs_together() {
    // English writes its third-person present as one form carrying number,
    // person and tense at once. Asking about them one at a time found no single
    // form for any of them, so a German sieht crossed as the bare headword and
    // the sentence read "The man see". The features that cross are the largest
    // set the target can still spell together.
    use uast_natural_language::Translator;

    let german: LanguageTag = "de".parse().expect("a tag");
    let english = "en".parse().expect("a tag");
    let mut catalog = Catalog::seed_english();
    catalog
        .lexicon
        .extend(Catalog::seed_german().lexicon.iter().cloned());
    let translator = Translator::new()
        .with_lexicon(&catalog)
        .in_profile(&german, LanguageProfile::german())
        .in_profile(&english, LanguageProfile::english())
        .say(&german, &english, "sehen", "see")
        .say(&german, &english, "Mann", "man")
        .say(&german, &english, "der", "the");
    let source = DependencyAnalysis::from_conllu(
        "1\tDer\tder\tDET\t_\t_\t2\tdet\t_\t_\n\
         2\tMann\tMann\tNOUN\t_\tNumber=Sing\t3\tnsubj\t_\t_\n\
         3\tsieht\tsehen\tVERB\t_\tMood=Ind|Number=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let realized = translator
        .realize(&catalog, &source, &german, &english)
        .expect("written");
    assert_eq!(realized.text, "The man sees");
}

#[test]
fn the_feature_given_up_is_the_one_the_target_cannot_say() {
    // Spanish `dar` writes number, person, mood and tense together for its third
    // person: `da` is `Number=Sing|Person=3|Mood=Ind|Tense=Pres`. A German
    // second person has no Spanish form, so one feature must go -- and the one to
    // go is the person, not the tense the target *can* say. Choosing by "fewest
    // forms in the paradigm" dropped the tense instead.
    use uast_natural_language::Translator;

    let german: LanguageTag = "de".parse().expect("a tag");
    let spanish: LanguageTag = "es".parse().expect("a tag");
    let mut catalog = Catalog::seed_german();
    let mut sparse_dar = Catalog::seed_spanish()
        .lexicon
        .into_iter()
        .find(|entry| entry.headword == "dar")
        .expect("Spanish seed dar");
    sparse_dar
        .inflections
        .retain(|inf| matches!(inf.form.as_str(), "da" | "dar"));
    catalog.lexicon.push(sparse_dar);
    let translator = Translator::new()
        .with_lexicon(&catalog)
        .in_profile(&german, LanguageProfile::german())
        .in_profile(&spanish, LanguageProfile::spanish())
        .say(&german, &spanish, "geben", "dar");
    let source = DependencyAnalysis::from_conllu(
        "1\tgibst\tgeben\tVERB\t_\tMood=Ind|Number=Sing|Person=2|Tense=Pres\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let translated = translator
        .translate(&source, &german, &spanish)
        .expect("a translation");
    let kept: Vec<String> = translated.words[0]
        .features
        .iter()
        .map(|feature| feature.to_string())
        .collect();
    assert!(kept.contains(&"Tense=Pres".to_string()), "{:?}", kept);
    assert!(!kept.iter().any(|f| f.starts_with("Person")), "{:?}", kept);
}

#[test]
fn a_feature_credited_to_the_hop_must_be_stated_by_the_form_written() {
    // English lists `actress` -- feminine, and singular -- and writes the plural
    // of `actor` by rule, which states number alone. A feminine plural source
    // therefore cannot keep its gender: keeping it would select `actress` for a
    // plural, and the rule that writes `actors` says nothing about gender. The
    // plural is what crosses, and the gender is what is lost.
    use uast_natural_language::Translator;

    let spanish: LanguageTag = "es".parse().expect("a tag");
    let english: LanguageTag = "en".parse().expect("a tag");
    let actor = Lexeme {
        headword: "actor".to_string(),
        language: english.clone(),
        upos: Some(UPos::Noun),
        inflections: vec![
            uast_core::Inflection {
                form: "actor".to_string(),
                features: vec!["Number=Sing".parse().expect("a UD feature")],
                dialect: None,
            },
            uast_core::Inflection {
                form: "actress".to_string(),
                features: vec![
                    "Number=Sing".parse().expect("a UD feature"),
                    "Gender=Fem".parse().expect("a UD feature"),
                ],
                dialect: None,
            },
        ],
        ..Lexeme::default()
    };
    let mut catalog = Catalog::seed_spanish();
    catalog.lexicon.push(actor);
    let translator = Translator::new()
        .with_lexicon(&catalog)
        .in_profile(&spanish, LanguageProfile::spanish())
        .in_profile(&english, LanguageProfile::english())
        .say(&spanish, &english, "actriz", "actor");
    let source = DependencyAnalysis::from_conllu(
        "1\tactrices\tactriz\tNOUN\t_\tGender=Fem|Number=Plur\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let translated = translator
        .translate(&source, &spanish, &english)
        .expect("a translation");
    let kept: Vec<String> = translated.words[0]
        .features
        .iter()
        .map(|feature| feature.to_string())
        .collect();
    assert!(kept.contains(&"Number=Plur".to_string()), "{:?}", kept);
    assert!(!kept.iter().any(|f| f.starts_with("Gender")), "{:?}", kept);
}

#[test]
fn a_rejected_combined_case_is_not_restored_by_its_name() {
    // A feature value is not its category. `Case=Nom` and `Case=Acc,Nom` are
    // different requests, and a hop that kept only the explicit nominative once
    // copied the combined case back beside it -- because it matched by *name* --
    // and the realizer then could not use the nominative form recorded for the
    // word.
    use uast_natural_language::Translator;

    let german: LanguageTag = "de".parse().expect("a tag");
    let russian: LanguageTag = "ru".parse().expect("a tag");
    let mut catalog = Catalog::seed_german();
    catalog
        .lexicon
        .extend(Catalog::seed_russian().lexicon.iter().cloned());
    let translator = Translator::new()
        .with_lexicon(&catalog)
        .in_profile(&german, LanguageProfile::german())
        .in_profile(&russian, LanguageProfile::russian())
        .say(&german, &russian, "Haus", "дом");
    let source = DependencyAnalysis::from_conllu(
        "1\tHaus\tHaus\tNOUN\t_\tCase=Acc,Nom|Case=Nom|Gender=Neut|Number=Sing\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let translated = translator
        .translate(&source, &german, &russian)
        .expect("a translation");
    let cases: Vec<String> = translated.words[0]
        .features
        .iter()
        .filter(|feature| feature.name.as_str() == "Case")
        .map(|feature| feature.to_string())
        .collect();
    assert!(
        !cases.iter().any(|case| case == "Case=Acc,Nom"),
        "the rejected combined case came back: {:?}",
        cases
    );
}

#[test]
fn a_five_feature_verb_still_keeps_what_one_form_needs() {
    // A German finite verb can carry `VerbForm=Fin` beside mood, number, person
    // and tense. English's third person singular rule needs number, person and
    // tense together, so dropping one feature at a time scores zero at every
    // step and a greedy search gives up the tense before reaching the mood it
    // should have dropped -- leaving the verb as its headword. Trying the
    // largest spellable subset finds the three the rule needs.
    use uast_natural_language::Translator;

    let german: LanguageTag = "de".parse().expect("a tag");
    let english: LanguageTag = "en".parse().expect("a tag");
    let mut catalog = Catalog::seed_english();
    catalog
        .lexicon
        .extend(Catalog::seed_german().lexicon.iter().cloned());
    let translator = Translator::new()
        .with_lexicon(&catalog)
        .in_profile(&german, LanguageProfile::german())
        .in_profile(&english, LanguageProfile::english())
        .say(&german, &english, "sehen", "see")
        .say(&german, &english, "Mann", "man")
        .say(&german, &english, "der", "the");
    let source = DependencyAnalysis::from_conllu(
        "1\tDer\tder\tDET\t_\t_\t2\tdet\t_\t_\n\
         2\tMann\tMann\tNOUN\t_\tNumber=Sing\t3\tnsubj\t_\t_\n\
         3\tsieht\tsehen\tVERB\t_\tMood=Ind|Number=Sing|Person=3|Tense=Pres|VerbForm=Fin\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let realized = translator
        .realize(&catalog, &source, &german, &english)
        .expect("written");
    assert_eq!(realized.text, "The man sees");
}

#[test]
fn a_frequent_mapping_that_cannot_say_the_morpheme_yields_to_one_that_can() {
    // Two mappings for one source lemma: the common one has only a present
    // form, the rare one has the past the source needs. Ranking by frequency
    // alone picks the common one and the translation fails; a mapping that
    // cannot express what the source word says is no use however common it is.
    use uast_natural_language::Translator;

    let german: LanguageTag = "de".parse().expect("a tag");
    let english: LanguageTag = "en".parse().expect("a tag");
    let verb = |word: &str, form: &str, tense: &str, frequency: u64| Lexeme {
        headword: word.to_string(),
        language: english.clone(),
        upos: Some(UPos::Verb),
        frequency,
        inflections: vec![uast_core::Inflection {
            form: form.to_string(),
            features: vec![tense.parse().expect("a UD feature")],
            dialect: None,
        }],
        ..Lexeme::default()
    };
    let mut catalog = Catalog::seed_german();
    catalog
        .lexicon
        .push(verb("erblicken", "erblickte", "Tense=Past", 1));
    catalog
        .lexicon
        .push(verb("sehen", "see", "Tense=Pres", 400));
    let translator = Translator::new()
        .with_lexicon(&catalog)
        .in_profile(&german, LanguageProfile::german())
        .in_profile(&english, LanguageProfile::english())
        .say(&german, &english, "sehen", "erblicken")
        .say(&german, &english, "sehen", "sehen");
    let source =
        DependencyAnalysis::from_conllu("1\tsah\tsehen\tVERB\t_\tTense=Past\t0\troot\t_\t_\n")
            .expect("an analysis");
    let translated = translator
        .translate(&source, &german, &english)
        .expect("a translation");
    assert_eq!(translated.words[0].lemma.as_deref(), Some("erblicken"));
}

#[test]
fn annotation_order_does_not_change_the_form_written() {
    // Two feature subsets can score equally. Comparing their names in the order
    // the annotation listed them would make the same word translate differently
    // when its features were written in another order -- so the comparison is on
    // sorted names.
    use uast_natural_language::Translator;

    let spanish: LanguageTag = "es".parse().expect("a tag");
    let english: LanguageTag = "en".parse().expect("a tag");
    let mut catalog = Catalog::seed_spanish();
    catalog
        .lexicon
        .extend(Catalog::seed_english().lexicon.iter().cloned());
    let translator = Translator::new()
        .with_lexicon(&catalog)
        .in_profile(&spanish, LanguageProfile::spanish())
        .in_profile(&english, LanguageProfile::english());
    let realize = |features: &str| {
        let block = format!("1\tcasa\tcasa\tNOUN\t_\t{features}\t0\troot\t_\t_\n");
        let source = DependencyAnalysis::from_conllu(&block).expect("an analysis");
        translator
            .translate(&source, &spanish, &english)
            .expect("a translation")
            .words[0]
            .features
            .iter()
            .map(|feature| feature.to_string())
            .collect::<Vec<_>>()
    };
    let mut first = realize("Gender=Fem|Number=Plur");
    let mut second = realize("Number=Plur|Gender=Fem");
    first.sort();
    second.sort();
    assert_eq!(first, second);
}
