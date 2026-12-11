//! Reading and writing Swahili: a language shaped like English whose verb is
//! one word carrying what agrees with it.
//!
//! Swahili reads from where its words stand, as English does: the phrase before
//! the verb is the subject, the phrase after it the object. What it does not
//! share with English is what a word holds. A verb carries its subject as a
//! prefix and its object, when it names one, as a second -- *ninasoma* is
//! *ni-na-soma*, I-read -- and which prefix a noun takes is decided by the noun
//! class it belongs to. This crate adds letters at the end of a word and copies
//! a feature from one word to another; it writes no prefix and knows no class.
//! So the profile states no agreement at all, and a verb is one lexicon word,
//! written as Swahili writes it.
//!
//! Because the verb carries the subject, a clause may write it or leave it out:
//! *Mimi ninasoma kitabu* and *Ninasoma kitabu* are one sentence written two
//! ways. Both are read and both are written back.
//!
//! ```text
//! Mimi ninasoma kitabu.   I read a book.
//! ```

use uast_core::{DependencyAnalysis, LanguageTag, UPos, UniversalRelation};
use uast_natural_language::{
    Catalog, Chunker, ClauseOrder, LanguageProfile, NullSubject, Realizer,
};

fn swahili() -> LanguageTag {
    "sw".parse().expect("a language tag")
}

/// The sentence this file is about, read and written again.
const SENTENCE: &str = "Mimi ninasoma kitabu.";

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

/// A word with `relation` and nothing else, for asking the order table where a
/// relation stands.
fn synthetic(relation: &str) -> uast_core::SyntacticWord {
    uast_core::SyntacticWord {
        form: String::new(),
        lemma: None,
        upos: UPos::Noun,
        xpos: None,
        features: Vec::new(),
        head: None,
        relation: relation.parse().expect("a relation"),
        span: None,
        misc: None,
        concept: None,
        morphemes: Vec::new(),
    }
}

#[test]
fn the_swahili_seed_reads_and_writes_a_sentence() {
    let catalog = Catalog::seed_swahili();
    let profile = LanguageProfile::swahili();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse(SENTENCE, &swahili())
        .expect("it reads");
    // What was read is a tree, and not merely a list of words that happens to
    // print: one root, every other word hanging from one.
    analysis.check().expect("a tree");
    assert_eq!(
        analysis
            .words
            .iter()
            .map(|word| word.form.as_str())
            .collect::<Vec<_>>(),
        ["Mimi", "ninasoma", "kitabu", "."]
    );
    // The verb is the root and the sentence's one word with a prefix in it:
    // ni- *I*, -na- the present, soma *read*. It is a word of the analysis, not
    // three.
    let verb = at(&analysis, "ninasoma");
    assert_eq!(analysis.words[verb].upos, UPos::Verb);
    assert_eq!(
        analysis.words[verb].relation.relation,
        UniversalRelation::Root
    );
    assert_eq!(
        analysis.words[verb].lemma.as_deref(),
        Some("ninasoma"),
        "the prefix is part of the headword, not a morpheme taken off it"
    );
    // *Mimi* is the subject because of where it stands; the verb agrees with it
    // in the word's own letters, which the analysis does not see as agreement.
    let subject = at(&analysis, "Mimi");
    assert_eq!(analysis.words[subject].upos, UPos::Pron);
    assert_eq!(
        (
            analysis.words[subject].relation.relation,
            analysis.words[subject].head
        ),
        (UniversalRelation::Nsubj, Some(verb))
    );
    // *kitabu* is the object, and stands after the verb.
    let object = at(&analysis, "kitabu");
    assert_eq!(analysis.words[object].upos, UPos::Noun);
    assert_eq!(
        (
            analysis.words[object].relation.relation,
            analysis.words[object].head
        ),
        (UniversalRelation::Obj, Some(verb))
    );
    let period = at(&analysis, ".");
    assert_eq!(
        (
            analysis.words[period].relation.relation,
            analysis.words[period].head
        ),
        (UniversalRelation::Punct, Some(verb))
    );

    let written = Realizer::new(&catalog)
        .realize(&analysis, &swahili(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
}

#[test]
fn a_swahili_clause_may_leave_out_the_subject_its_verb_carries() {
    // *ninasoma* carries ni-, *I*, so the pronoun is optional: the same clause
    // with it left out is the same sentence. The profile allows a clause
    // without a stated subject, and the reader accepts a clause that opens with
    // its verb.
    let catalog = Catalog::seed_swahili();
    let profile = LanguageProfile::swahili();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse("Ninasoma kitabu.", &swahili())
        .expect("the verb carries its subject");
    analysis.check().expect("a tree");
    let verb = at(&analysis, "Ninasoma");
    assert_eq!(
        analysis.words[verb].relation.relation,
        UniversalRelation::Root
    );
    assert!(
        analysis
            .words
            .iter()
            .all(|word| word.relation.relation != UniversalRelation::Nsubj),
        "no word states the subject"
    );
    assert_eq!(
        analysis.words[at(&analysis, "kitabu")].relation.relation,
        UniversalRelation::Obj
    );
    let written = Realizer::new(&catalog)
        .realize(&analysis, &swahili(), &profile)
        .expect("it writes");
    assert_eq!(written.text, "Ninasoma kitabu.");
}

#[test]
fn a_dependent_stands_where_swahili_writes_it() {
    // The relation table is English's, except for the adjective: the subject
    // precedes the verb and the object follows it, and Swahili marks no role.
    let profile = LanguageProfile::swahili();
    assert_eq!(
        profile.order.key(&synthetic("nsubj"), None).0,
        uast_core::Side::Before
    );
    assert_eq!(
        profile.order.key(&synthetic("obj"), None).0,
        uast_core::Side::After
    );
    // The adjective goes after its noun -- *kitabu kizuri*, a good book.
    assert_eq!(
        profile.order.key(&synthetic("amod"), None).0,
        uast_core::Side::After
    );
    assert_eq!(
        LanguageProfile::english()
            .order
            .key(&synthetic("amod"), None)
            .0,
        uast_core::Side::Before
    );
}

#[test]
fn the_swahili_profile_states_what_swahili_writes() {
    let profile = LanguageProfile::swahili();
    // A subject-first clause, read by place because nothing marks a role.
    assert_eq!(profile.clause_order, ClauseOrder::SubjectFirst);
    assert_eq!(ClauseOrder::of(&profile), ClauseOrder::SubjectFirst);
    assert_eq!(
        profile.case_marking,
        uast_natural_language::CaseMarking::None
    );
    assert!(!profile.case_marking.marks());
    // Noun-class and subject-prefix agreement is not stated, because none of
    // the crate's mechanisms can write a prefix: the fields are empty rather
    // than filled with a rule that would write wrong words.
    assert!(profile.agreement.marked.is_empty());
    assert!(profile.agreement.relations.is_empty());
    assert!(profile.suffixes.is_empty());
    assert!(profile.inflects.is_empty());
    // No case on a word, no particle after a phrase, no relative pronoun:
    // *amba-* plus a relative prefix is a prefix, and there is no word to list.
    assert!(profile.case.is_empty());
    assert!(profile.relatives.is_empty());
    assert!(profile.fusions.is_empty());
    // The verb carries its subject, so a clause may go without one.
    assert_eq!(profile.null_subject, NullSubject::Always);
    // Written with spaces between words, in a script that has letter case.
    assert!(profile.orthography.separates());
    assert!(profile.orthography.cased);
    // Numbers as English writes them: a point before the fraction, commas
    // between groups of three.
    assert!(profile.numbers.groups());
    assert_eq!(profile.numbers.decimal_separator, '.');
    assert_eq!(profile.numbers.grouping_separator, Some(','));
    assert_eq!(
        profile.numbers.write("1000.5").expect("it writes"),
        "1,000.5"
    );
}

#[test]
fn the_swahili_seed_names_its_language() {
    let catalog = Catalog::seed_swahili();
    assert_eq!(catalog.languages.len(), 1);
    assert_eq!(catalog.languages[0].code.as_str(), "sw");
    assert_eq!(
        catalog.languages[0].family,
        uast_core::LanguageFamily::NigerCongo
    );
    // Every entry is a Swahili word, and the verb is one word: no prefix has
    // been split off it to be listed on its own.
    let headwords: Vec<&str> = catalog
        .lexicon
        .iter()
        .map(|entry| entry.headword.as_str())
        .collect();
    for entry in &catalog.lexicon {
        assert_eq!(
            entry.language,
            swahili(),
            "{} is not an sw word",
            entry.headword
        );
    }
    assert!(headwords.contains(&"ninasoma"));
    assert!(!headwords.contains(&"soma"));
    // *ni* is the copula and a headword; what is *not* a headword is the first
    // person prefix the verb carries, which is bound inside *ninasoma*.
    assert!(headwords.contains(&"ni"));
    assert!(!headwords.contains(&"na"));
    assert!(!headwords.contains(&"nina"));

    let built = Catalog::seed_swahili().with_languages();
    assert_eq!(built.languages.len(), 1);
    assert_eq!(built.languages[0].code.as_str(), "sw");
    // The record comes from the lexicon when the seed's own is set aside.
    let rebuilt = Catalog {
        languages: Vec::new(),
        ..Catalog::seed_swahili()
    }
    .with_languages();
    assert_eq!(rebuilt.languages.len(), 1);
    assert_eq!(rebuilt.languages[0].code.as_str(), "sw");
}

#[test]
fn a_swahili_sentence_round_trips_through_its_lexicon_as_a_file() {
    // A seed is data: it goes to JSON, comes back, and reads and writes the
    // same sentence.
    let catalog = Catalog::seed_swahili();
    let json = catalog.to_json().expect("it writes");
    let back = Catalog::from_json(&json).expect("it reads");
    assert_eq!(back, catalog);
    let profile = LanguageProfile::swahili();
    let analysis = Chunker::new(&back, &profile)
        .analyse(SENTENCE, &swahili())
        .expect("it reads");
    let written = Realizer::new(&back)
        .realize(&analysis, &swahili(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
}
