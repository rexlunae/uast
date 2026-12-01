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

use uast_core::{DependencyAnalysis, LanguageTag, UniversalRelation};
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
    let catalog = Catalog::seed_russian();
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
