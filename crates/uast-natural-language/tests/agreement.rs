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
