//! Reading and writing Modern Standard Arabic: a language whose clause opens
//! with its verb, written right to left, whose article is part of its noun.
//!
//! Arabic has no separate article to read: ال is written against the noun it
//! defines -- الكتاب, *the book* -- so a noun phrase is one word, and the
//! lexicon lists *the book* rather than *the* and *book*.
//!
//! Its verbal clause opens with the verb: *reads the child the book*. This crate
//! holds two clause shapes, subject-first and verb-last, and a verb-initial one
//! is neither, so the profile states the one that reads and the gap is recorded
//! there. What that costs is visible here: the reader finds the verb, has no
//! subject before it, and reads the noun phrase after it as the object -- so a
//! clause of a verb and one phrase reads and writes, and a clause of a verb and
//! two is refused at the third word.
//!
//! Nothing is reversed. No type here holds a writing direction, so a sentence is
//! held and written in logical order, the order it is read and spoken in, and a
//! display layer lays right-to-left text out. See `LanguageProfile::arabic`.
//!
//! ```text
//! يقرأ الكتاب.   He reads the book.
//! ```

use uast_core::{DependencyAnalysis, LanguageTag, Side, UPos, UniversalRelation};
use uast_natural_language::{
    Catalog, Chunker, ClauseOrder, LanguageProfile, NullSubject, Realizer,
};

fn arabic() -> LanguageTag {
    "ar".parse().expect("a language tag")
}

/// The sentence this file is about, read and written again.
/// The sentence the seed is built for. Arabic's verbal clause opens with its
/// verb and then names the subject and the object: *يقرأ الطفل الكتاب*, "the
/// child reads the book".
const SENTENCE: &str = "يقرأ الطفل الكتاب.";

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

/// The relation of the word written `form`, and the form of its head.
fn role(analysis: &DependencyAnalysis, form: &str) -> (UniversalRelation, Option<String>) {
    let word = &analysis.words[at(analysis, form)];
    (
        word.relation.relation,
        word.head.map(|head| analysis.words[head].form.clone()),
    )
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
fn the_arabic_seed_reads_and_writes_a_sentence() {
    let catalog = Catalog::seed_arabic();
    let profile = LanguageProfile::arabic();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse(SENTENCE, &arabic())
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
        ["يقرأ", "الطفل", "الكتاب", "."]
    );
    // The verb opens the clause and is its root.
    let verb = at(&analysis, "يقرأ");
    assert_eq!(analysis.words[verb].upos, UPos::Verb);
    assert_eq!(
        analysis.words[verb].relation.relation,
        UniversalRelation::Root
    );
    assert_eq!(analysis.words[verb].head, None);
    // الكتاب is the verb's object, and one word: ال is part of it and is not a
    // determiner the reader went looking for.
    assert_eq!(analysis.words[at(&analysis, "الكتاب")].upos, UPos::Noun);
    assert_eq!(
        role(&analysis, "الكتاب"),
        (UniversalRelation::Obj, Some("يقرأ".to_string()))
    );
    assert!(analysis.words.iter().all(|word| word.upos != UPos::Det));
    // No word carries a case: modern written Arabic writes none.
    assert!(analysis.words.iter().all(|word| {
        word.features
            .iter()
            .all(|case| case.name.as_str() != "Case")
    }));
    // The full stop hangs from the root, at the end.
    assert_eq!(
        analysis.words.last().map(|word| word.upos),
        Some(UPos::Punct)
    );
    assert_eq!(analysis.words.last().and_then(|word| word.head), Some(verb));

    let written = Realizer::new(&catalog)
        .realize(&analysis, &arabic(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
}

#[test]
fn a_verb_initial_clause_reads_its_subject_then_its_object() {
    // Arabic's verbal clause is يقرأ الطفل الكتاب, *the child reads the book*:
    // verb, subject, object. The verb-initial shape makes the first phrase the
    // subject and the second the object, and the sentence writes back as it
    // was written.
    let catalog = Catalog::seed_arabic();
    let profile = LanguageProfile::arabic();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse("يقرأ الطفل الكتاب.", &arabic())
        .expect("the reader opens with the verb");
    analysis.check().expect("a tree");
    let verb = at(&analysis, "يقرأ");
    assert_eq!(analysis.words[verb].head, None);
    assert_eq!(
        role(&analysis, "الطفل"),
        (UniversalRelation::Nsubj, Some("يقرأ".to_string()))
    );
    assert_eq!(
        role(&analysis, "الكتاب"),
        (UniversalRelation::Obj, Some("يقرأ".to_string()))
    );
    let written = Realizer::new(&catalog)
        .realize(&analysis, &arabic(), &profile)
        .expect("it writes");
    assert_eq!(written.text, "يقرأ الطفل الكتاب.");
}

#[test]
fn a_verb_initial_clause_with_no_phrase_after_it_still_reads() {
    // A verb with no phrase at all: the subject is dropped, which Arabic's
    // verb agreement lets it be.
    let catalog = Catalog::seed_arabic();
    let profile = LanguageProfile::arabic();
    let dropped = Chunker::new(&catalog, &profile)
        .analyse("يقرأ.", &arabic())
        .expect("a subject may be left out");
    dropped.check().expect("a tree");
    assert_eq!(dropped.words[0].relation.relation, UniversalRelation::Root);
    assert_eq!(dropped.words.len(), 2);
}

#[test]
fn an_arabic_clause_opens_with_its_verb_and_is_spaced_and_uncased() {
    let profile = LanguageProfile::arabic();
    // The clause opens with its verb, and the profile says so rather than
    // leaving the reader to guess.
    assert_eq!(profile.clause_order, ClauseOrder::VerbInitial);
    assert_eq!(ClauseOrder::of(&profile), ClauseOrder::VerbInitial);
    // Written with spaces between words, in a script with no capital. Nothing
    // here says which way the text runs: Arabic's direction is modelled by no
    // type, and a sentence is held in logical order.
    assert!(profile.orthography.separates());
    assert!(!profile.orthography.cased);
    // A verb's dependents follow it, the subject before the object.
    let key = |relation: &str| profile.order.key(&synthetic(relation), None).0;
    assert_eq!(key("nsubj"), Side::After);
    assert_eq!(key("obj"), Side::After);
    // An adjective follows the noun it agrees with.
    assert_eq!(key("amod"), Side::After);
    // Agreement: gender and number on the adjective, and a verb taking them
    // from its subject.
    assert_eq!(
        profile.agreement.marked,
        [
            "Gender".parse().expect("a feature name"),
            "Number".parse().expect("a feature name"),
        ]
    );
    assert!(
        profile
            .agreement
            .relations
            .contains(&UniversalRelation::Amod)
    );
    assert_eq!(
        profile.agreement.from_dependent,
        [(UniversalRelation::Nsubj, UPos::Verb)]
    );
    assert_eq!(profile.inflects.len(), 2);
    // No case written on a word and no particle marking one, and the text is
    // not cut at its punctuation as a particle-marked language's would be.
    assert!(profile.case.is_empty());
    assert!(!profile.case_marking.marks());
    assert!(profile.case_marking.marker("ال").is_none());
    // Arabic's plurals and verb forms interleave vowels between a root's
    // consonants, which a suffix rule cannot write.
    assert!(profile.suffixes.is_empty());
    assert!(profile.fusions.is_empty());
    // The relative pronoun is a word of its own.
    assert_eq!(profile.relatives, ["الذي"]);
    // The verb agrees with a subject it may drop, so a clause may go without.
    assert_eq!(profile.null_subject, NullSubject::Always);
}

#[test]
fn the_arabic_seed_names_its_language() {
    let catalog = Catalog::seed_arabic();
    assert_eq!(catalog.languages.len(), 1);
    assert_eq!(catalog.languages[0].code.as_str(), "ar");
    assert_eq!(
        catalog.languages[0].family,
        uast_core::LanguageFamily::AfroAsiatic
    );
    // Every entry is an Arabic word. The article is written against its noun
    // in prose, and the one determiner entry is the article itself, listed as
    // a word so that a hop which carries a source's article has somewhere to
    // put it.
    for entry in &catalog.lexicon {
        assert_eq!(
            entry.language,
            arabic(),
            "{} is not an ar word",
            entry.headword
        );
        assert!(
            entry.upos != Some(UPos::Det) || entry.headword == "ال",
            "{} is a determiner that is not the article",
            entry.headword
        );
    }
    let headwords: Vec<&str> = catalog
        .lexicon
        .iter()
        .map(|entry| entry.headword.as_str())
        .collect();
    assert!(headwords.contains(&"يقرأ"));
    assert!(headwords.contains(&"الكتاب"));
    // The book is one headword with its article, not a bare noun.
    assert!(!headwords.contains(&"كتاب"));

    let built = Catalog::seed_arabic().with_languages();
    assert_eq!(built.languages.len(), 1);
    assert_eq!(built.languages[0].code.as_str(), "ar");
    // The record comes from the lexicon when the seed's own is set aside.
    let rebuilt = Catalog {
        languages: Vec::new(),
        ..Catalog::seed_arabic()
    }
    .with_languages();
    assert_eq!(rebuilt.languages.len(), 1);
    assert_eq!(rebuilt.languages[0].code.as_str(), "ar");
}

#[test]
fn a_tree_written_by_hand_is_written_as_the_words_it_names() {
    // A verb-initial tree is the one this profile reads, given by hand: the
    // realizer writes the verb first, then the subject and the object, and a
    // form the lexicon does not list is an error rather than a guess.
    let catalog = Catalog::seed_arabic();
    let profile = LanguageProfile::arabic();
    let analysis = DependencyAnalysis::from_conllu(concat!(
        "1\tيقرأ\tيقرأ\tVERB\t_\t_\t0\troot\t_\t_\n",
        "2\tالطفل\tالطفل\tNOUN\t_\t_\t1\tnsubj\t_\t_\n",
        "3\tالكتاب\tالكتاب\tNOUN\t_\t_\t1\tobj\t_\t_\n",
        "4\t.\t.\tPUNCT\t_\t_\t1\tpunct\t_\t_\n",
    ))
    .expect("a well-formed analysis");
    let written = Realizer::new(&catalog)
        .realize(&analysis, &arabic(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);

    // A verb whose form the lexicon does not have is an error, not a guess:
    // يكتب is *he writes*, and this seed lists يقرأ only.
    let unlisted = DependencyAnalysis::from_conllu(concat!(
        "1\tيكتب\tيكتب\tVERB\t_\t_\t0\troot\t_\t_\n",
        "2\tالكتاب\tالكتاب\tNOUN\t_\t_\t1\tobj\t_\t_\n",
    ))
    .expect("a well-formed analysis");
    assert!(
        Realizer::new(&catalog)
            .realize(&unlisted, &arabic(), &profile)
            .is_err()
    );
}

#[test]
fn an_arabic_sentence_round_trips_through_its_lexicon_as_a_file() {
    // A seed is data: it goes to JSON, comes back, and reads and writes the
    // same sentence. Arabic's letters are multi-byte and run right to left; a
    // file holds them in logical order, as the stream does.
    let catalog = Catalog::seed_arabic();
    let json = catalog.to_json().expect("it writes");
    let back = Catalog::from_json(&json).expect("it reads");
    assert_eq!(back, catalog);
    let profile = LanguageProfile::arabic();
    let analysis = Chunker::new(&back, &profile)
        .analyse(SENTENCE, &arabic())
        .expect("it reads");
    let written = Realizer::new(&back)
        .realize(&analysis, &arabic(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
    // The text is what was written, not a reversal of it: the verb opens it and
    // the full stop closes it.
    assert_eq!(written.text.chars().next(), Some('ي'));
    assert_eq!(written.text.chars().last(), Some('.'));
}

/// A transitive verb with its subject dropped: the one phrase after it is the
/// object it governs, not a subject that came after it. `يقرأ الكتاب` is *he
/// reads the book* -- the verb's valency says the phrase is what is read, and
/// nothing follows it that could be the object instead.
#[test]
fn a_dropped_subject_leaves_the_lone_phrase_as_the_object() {
    let catalog = Catalog::seed_arabic();
    let profile = LanguageProfile::arabic();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse("يقرأ الكتاب.", &arabic())
        .expect("it reads");
    analysis.check().expect("a tree");
    assert_eq!(
        role(&analysis, "الكتاب"),
        (UniversalRelation::Obj, Some("يقرأ".to_string()))
    );
    // No word was made a subject to fill the gap the dropped one left.
    assert!(
        analysis
            .words
            .iter()
            .all(|word| word.relation.relation != UniversalRelation::Nsubj),
        "{}",
        analysis.to_conllu()
    );
    // And it is still a sentence the language writes.
    let written = Realizer::new(&catalog)
        .realize(&analysis, &arabic(), &profile)
        .expect("it writes");
    assert_eq!(written.text, "يقرأ الكتاب.");
}
