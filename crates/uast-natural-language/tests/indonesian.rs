//! Reading and writing Indonesian: a language shaped like English and
//! inflecting like Chinese.
//!
//! Indonesian reads the way English does and marks nothing at all. Its clause
//! is subject, verb, object, and no word carries a feature that says otherwise:
//! the verb does not agree with its subject, the noun does not mark its plural,
//! the adjective does not agree with its noun, and there is no case anywhere. So
//! the profile states what English states about clause order and nothing about
//! agreement, and the crate reads a clause from where its words stand.
//!
//! What it shares with Chinese and Korean is the rest of the absence: no
//! article, no copula in a predicate that is an adjective, no relative pronoun
//! -- *yang* is a nominaliser, not a word that carries a role -- and nothing
//! inflected.
//!
//! What it has that neither has is a demonstrative written after its noun:
//! *kucing itu*, that cat. The crate's reader reads what precedes a noun and
//! stops at the noun, so a clause that opens with *kucing itu* is refused; see
//! `Catalog::seed_indonesian` for what that costs the seed, and
//! `LanguageProfile::indonesian` for what it does not cost the profile.
//!
//! ```text
//! Kucing tidur.   The cat sleeps.
//! ```

use uast_core::{DependencyAnalysis, LanguageTag, UPos, UniversalRelation};
use uast_natural_language::{
    Catalog, Chunker, ClauseOrder, LanguageProfile, NullSubject, Realizer,
};

fn indonesian() -> LanguageTag {
    "id".parse().expect("a language tag")
}

/// The sentence this file is about, read and written again.
const SENTENCE: &str = "Kucing tidur.";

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
fn the_indonesian_seed_reads_and_writes_a_sentence() {
    let catalog = Catalog::seed_indonesian();
    let profile = LanguageProfile::indonesian();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse(SENTENCE, &indonesian())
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
        ["Kucing", "tidur", "."]
    );
    // The clause is subject, verb -- and the subject is the subject because of
    // where it stands, not because anything marks it: Indonesian marks nothing.
    let verb = at(&analysis, "tidur");
    assert_eq!(analysis.words[verb].upos, UPos::Verb);
    assert_eq!(
        analysis.words[verb].relation.relation,
        UniversalRelation::Root
    );
    let subject = at(&analysis, "Kucing");
    assert_eq!(analysis.words[subject].upos, UPos::Noun);
    assert_eq!(
        (
            analysis.words[subject].relation.relation,
            analysis.words[subject].head
        ),
        (UniversalRelation::Nsubj, Some(verb))
    );
    // No word carries a feature: the verb is one form for every subject, and
    // the noun is one form for one or many.
    for word in &analysis.words {
        assert!(word.features.is_empty(), "{}", word.form);
    }
    let period = at(&analysis, ".");
    assert_eq!(
        (
            analysis.words[period].relation.relation,
            analysis.words[period].head
        ),
        (UniversalRelation::Punct, Some(verb))
    );

    let written = Realizer::new(&catalog)
        .realize(&analysis, &indonesian(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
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
        morphemes: Vec::new(),
    }
}

#[test]
fn a_dependent_stands_where_indonesian_writes_it() {
    // The relation table is English's, except for the adjective: the subject
    // precedes the verb and the object follows it, as they do in English, and
    // nothing marks either, because Indonesian marks no role.
    let profile = LanguageProfile::indonesian();
    assert_eq!(
        profile.order.key(&synthetic("nsubj"), None).0,
        uast_core::Side::Before
    );
    assert_eq!(
        profile.order.key(&synthetic("obj"), None).0,
        uast_core::Side::After
    );
    // The adjective goes after its noun -- *rumah besar*, a big house -- where
    // English puts it before.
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
    // The punctuation follows the clause, as it does in every profile here.
    assert_eq!(
        profile.order.key(&synthetic("punct"), None).0,
        uast_core::Side::After
    );
}

#[test]
fn an_indonesian_clause_needs_its_subject_stated() {
    // Indonesian drops a subject in conversation, but nothing on the verb says
    // which one was dropped, so the profile does not let the crate's reader
    // assume one. A clause that opens with its verb is refused, and the
    // refusal names the word.
    let catalog = Catalog::seed_indonesian();
    let profile = LanguageProfile::indonesian();
    let error = Chunker::new(&catalog, &profile)
        .analyse("tidur.", &indonesian())
        .expect_err("no subject is stated, and none may be assumed");
    assert!(error.to_string().contains("tidur"), "{error}");
}

#[test]
fn the_indonesian_profile_states_what_indonesian_writes() {
    let profile = LanguageProfile::indonesian();
    // A subject-first clause, read by place because nothing marks a role.
    assert_eq!(profile.clause_order, ClauseOrder::SubjectFirst);
    assert_eq!(
        ClauseOrder::of(&profile),
        ClauseOrder::SubjectFirst,
        "the reader is chosen from the profile's clause order"
    );
    assert_eq!(
        profile.case_marking,
        uast_natural_language::CaseMarking::None
    );
    assert!(!profile.case_marking.marks());
    // Nothing inflects, so nothing agrees, no word has case, and no suffix rule
    // exists: reduplication is not a suffix.
    assert!(profile.inflects.is_empty());
    assert!(profile.suffixes.is_empty());
    assert!(profile.agreement.marked.is_empty());
    assert!(profile.agreement.relations.is_empty());
    assert!(profile.case.is_empty());
    assert!(profile.fusions.is_empty());
    // *yang* is not a relative pronoun.
    assert!(profile.relatives.is_empty());
    // A clause states its subject, because the verb says nothing that would
    // recover a dropped one.
    assert_eq!(profile.null_subject, NullSubject::Never);
    // Written with spaces between words, in a script that has letter case.
    assert!(profile.orthography.separates());
    assert!(profile.orthography.cased);
    // Numbers the way Indonesian writes them: a comma before the fraction, a
    // point between groups of three.
    assert!(profile.numbers.groups());
    assert_eq!(profile.numbers.decimal_separator, ',');
    assert_eq!(profile.numbers.grouping_separator, Some('.'));
    assert_eq!(
        profile.numbers.write("1000.5").expect("it writes"),
        "1.000,5"
    );
}

#[test]
fn the_indonesian_seed_names_its_language() {
    let catalog = Catalog::seed_indonesian();
    assert_eq!(catalog.languages.len(), 1);
    assert_eq!(catalog.languages[0].code.as_str(), "id");
    assert_eq!(
        catalog.languages[0].family,
        uast_core::LanguageFamily::Austronesian
    );
    // Every entry is an Indonesian word.
    for entry in &catalog.lexicon {
        assert_eq!(
            entry.language,
            indonesian(),
            "{} is not an id word",
            entry.headword
        );
    }

    let built = Catalog::seed_indonesian().with_languages();
    assert_eq!(built.languages.len(), 1);
    assert_eq!(built.languages[0].code.as_str(), "id");
    // The record comes from the lexicon when the seed's own is set aside.
    let rebuilt = Catalog {
        languages: Vec::new(),
        ..Catalog::seed_indonesian()
    }
    .with_languages();
    assert_eq!(rebuilt.languages.len(), 1);
    assert_eq!(rebuilt.languages[0].code.as_str(), "id");
}

#[test]
fn a_determiner_after_its_noun_is_not_read_yet() {
    // Indonesian writes its demonstrative after its noun -- *kucing itu*, that
    // cat -- and the crate's reader reads a noun phrase as the words before the
    // noun and stops at it. So the sentence an Indonesian speaker would write
    // comes back with the demonstrative where a verb belongs. This is a limit
    // of the reader, recorded here so that the seed's shorter sentence is seen
    // for the choice it is and not for an accident.
    let mut catalog = Catalog::seed_indonesian();
    let mut itu = catalog.lexicon[0].clone();
    itu.headword = "itu".to_string();
    itu.upos = Some(UPos::Det);
    itu.inflections.clear();
    catalog.lexicon.push(itu);
    let error = Chunker::new(&catalog, &LanguageProfile::indonesian())
        .analyse("Kucing itu tidur.", &indonesian())
        .expect_err("a det after its noun is not read");
    assert!(error.to_string().contains("itu"), "{error}");
}

#[test]
fn an_indonesian_sentence_round_trips_through_its_lexicon_as_a_file() {
    // A seed is data: it goes to JSON, comes back, and reads and writes the
    // same sentence.
    let catalog = Catalog::seed_indonesian();
    let json = catalog.to_json().expect("it writes");
    let back = Catalog::from_json(&json).expect("it reads");
    assert_eq!(back, catalog);
    let profile = LanguageProfile::indonesian();
    let analysis = Chunker::new(&back, &profile)
        .analyse(SENTENCE, &indonesian())
        .expect("it reads");
    let written = Realizer::new(&back)
        .realize(&analysis, &indonesian(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
}
