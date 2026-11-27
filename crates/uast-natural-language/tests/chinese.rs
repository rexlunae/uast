//! Reading and writing Mandarin Chinese: a language written without spaces,
//! with no case, no articles, no agreement and no inflection.
//!
//! Chinese is where three of the crate's assumptions are measured at once.
//! ICU gives a piece of Chinese text its words, so the reader must not take a
//! piece for a word; the profile says the words run together when they are
//! written, so the realizer must not put a space between them; and no role is
//! marked at all -- no particle follows a phrase, as one does in Japanese -- so
//! a clause's roles come from where its words stand, as they do in English.
//!
//! ```text
//! 我喜欢猫。   I like cats.
//! ```

use uast_core::{DependencyAnalysis, LanguageTag, UPos, UniversalRelation};
use uast_natural_language::{Catalog, Chunker, LanguageProfile, Realizer};

fn chinese() -> LanguageTag {
    "zh".parse().expect("a language tag")
}

/// The sentence this file is about, read and written again.
const SENTENCE: &str = "我喜欢猫。";

/// The index of the word written `form`.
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

#[test]
fn the_chinese_seed_reads_and_writes_a_sentence() {
    let catalog = Catalog::seed_chinese();
    let profile = LanguageProfile::chinese();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse(SENTENCE, &chinese())
        .expect("it reads");
    // What was read is a tree, and not merely a list of words that happens to
    // print: one root, every other word hanging from one.
    analysis.check().expect("a tree");
    // The clause is subject, verb, object -- and 猫 is the object of 喜欢,
    // not the subject of it, because of where it stands.
    let verb = at(&analysis, "喜欢");
    assert_eq!(analysis.words[verb].upos, UPos::Verb);
    assert_eq!(
        analysis.words[verb].relation.relation,
        UniversalRelation::Root
    );
    let subject = at(&analysis, "我");
    assert_eq!(
        (
            analysis.words[subject].relation.relation,
            analysis.words[subject].head
        ),
        (UniversalRelation::Nsubj, Some(verb))
    );
    let object = at(&analysis, "猫");
    assert_eq!(
        (
            analysis.words[object].relation.relation,
            analysis.words[object].head
        ),
        (UniversalRelation::Obj, Some(verb))
    );

    let written = Realizer::new(&catalog)
        .realize(&analysis, &chinese(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
}

#[test]
fn the_chinese_seed_names_its_language() {
    // A catalog of `zh` words that carries no record of `zh` cannot say that a
    // Chinese sentence is Chinese. The record comes from the seed, and from
    // the lexicon when the seed's record is set aside.
    let catalog = Catalog::seed_chinese();
    assert_eq!(catalog.languages.len(), 1);
    assert_eq!(catalog.languages[0].code.as_str(), "zh");

    let built = Catalog::seed_chinese().with_languages();
    assert_eq!(built.languages.len(), 1);
    assert_eq!(built.languages[0].code.as_str(), "zh");
    let rebuilt = Catalog {
        languages: Vec::new(),
        ..Catalog::seed_chinese()
    }
    .with_languages();
    assert_eq!(rebuilt.languages.len(), 1);
    assert_eq!(rebuilt.languages[0].code.as_str(), "zh");
}

#[test]
fn a_chinese_sentence_round_trips_through_its_lexicon_as_a_file() {
    // A seed is data: it goes to JSON, comes back, and reads and writes the
    // same sentence. A language whose words carry no features is the easy
    // case for that, and being the easy case is worth stating.
    let catalog = Catalog::seed_chinese();
    let json = catalog.to_json().expect("it writes");
    let back = Catalog::from_json(&json).expect("it reads");
    assert_eq!(back, catalog);
    let profile = LanguageProfile::chinese();
    let analysis = Chunker::new(&back, &profile)
        .analyse(SENTENCE, &chinese())
        .expect("it reads");
    let written = Realizer::new(&back)
        .realize(&analysis, &chinese(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
}

#[test]
fn a_clause_may_drop_its_subject() {
    // Chinese drops the subject whenever the context has already said it: 喜欢猫
    // is *likes cats* with nothing before the verb. The profile allows it, and
    // the analysis is still a tree with the verb at its root.
    let catalog = Catalog::seed_chinese();
    let profile = LanguageProfile::chinese();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse("喜欢猫。", &chinese())
        .expect("a subject may be left out");
    analysis.check().expect("a tree");
    let verb = at(&analysis, "喜欢");
    assert_eq!(
        analysis.words[verb].relation.relation,
        UniversalRelation::Root
    );
    let written = Realizer::new(&catalog)
        .realize(&analysis, &chinese(), &profile)
        .expect("it writes");
    assert_eq!(written.text, "喜欢猫。");
}

#[test]
fn reading_and_writing_are_deterministic() {
    // The reader is deterministic and the realizer is too: the same text read
    // twice gives the same tree, and that tree written twice gives the same
    // text. Nothing here depends on a model.
    let catalog = Catalog::seed_chinese();
    let profile = LanguageProfile::chinese();
    let read = || {
        Chunker::new(&catalog, &profile)
            .analyse(SENTENCE, &chinese())
            .expect("it reads")
    };
    let first = read();
    assert_eq!(first, read());
    let write = |analysis: &DependencyAnalysis| {
        Realizer::new(&catalog)
            .realize(analysis, &chinese(), &profile)
            .expect("it writes")
            .text
    };
    assert_eq!(write(&first), write(&first));
}
