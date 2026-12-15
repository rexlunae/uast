//! Reading and writing Korean: a language built like Japanese and written like
//! English.
//!
//! Korean puts every phrase before its verb and says what each phrase plays
//! with a particle after it -- 가 the subject, 을 the object -- which is how a
//! Japanese clause is read. What it does not share with Japanese is how its
//! text looks: Korean sets its words apart with spaces, and it has no letter
//! case to open a sentence with. What it shares with Chinese is what it leaves
//! out: no article, no agreement, no case on a noun, no subject a clause cannot
//! go without.
//!
//! What it shares with neither is the josa: a particle is written against its
//! noun, 아이가 and 책을, and this crate's spaced reader cannot tell that 아이가
//! is 아이 and 가. The seed therefore writes each josa as a word after its noun
//! -- 아이 가 책 을 읽는다 -- where the reader looks for it; see
//! `Catalog::seed_korean`.
//!
//! ```text
//! 아이 가 책 을 읽는다.   The child reads the book.
//! ```

use uast_core::{DependencyAnalysis, Feature, LanguageTag, UPos, UniversalRelation};
use uast_natural_language::{
    Catalog, Chunker, ClauseOrder, LanguageProfile, NullSubject, Realizer,
};

fn korean() -> LanguageTag {
    "ko".parse().expect("a language tag")
}

/// The sentence this file is about, read and written again.
const SENTENCE: &str = "아이 가 책 을 읽는다.";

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

/// A UD feature written out.
fn feature(text: &str) -> Feature {
    text.parse().expect("a UD feature")
}

/// A word with `relation` and nothing else, for asking the order table where a
/// relation stands.
fn synthetic(relation: &str) -> uast_core::SyntacticWord {
    uast_core::SyntacticWord {
        form: String::new(),
        lemma: None,
        upos: UPos::X,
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
fn the_korean_seed_reads_and_writes_a_sentence() {
    let catalog = Catalog::seed_korean();
    let profile = LanguageProfile::korean();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse(SENTENCE, &korean())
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
        ["아이", "가", "책", "을", "읽는다", "."]
    );
    // The verb is the root, and it is the last word of the clause.
    let verb = at(&analysis, "읽는다");
    assert_eq!(analysis.words[verb].upos, UPos::Verb);
    assert_eq!(
        analysis.words[verb].relation.relation,
        UniversalRelation::Root
    );
    // 아이 is the subject of 읽는다 because 가 follows it, and 책 is the object
    // because 을 follows it -- not because of where either stands.
    assert_eq!(
        role(&analysis, "아이"),
        (UniversalRelation::Nsubj, Some("읽는다".to_string()))
    );
    assert_eq!(
        role(&analysis, "책"),
        (UniversalRelation::Obj, Some("읽는다".to_string()))
    );
    // Each particle is a `case` of the noun before it, and hangs from it.
    assert_eq!(
        role(&analysis, "가"),
        (UniversalRelation::Case, Some("아이".to_string()))
    );
    assert_eq!(
        role(&analysis, "을"),
        (UniversalRelation::Case, Some("책".to_string()))
    );
    assert_eq!(analysis.words[at(&analysis, "가")].upos, UPos::Adp);
    // The full stop hangs from the root, at the end.
    assert_eq!(
        analysis.words.last().map(|word| word.upos),
        Some(UPos::Punct)
    );
    assert_eq!(analysis.words.last().and_then(|word| word.head), Some(verb));

    let written = Realizer::new(&catalog)
        .realize(&analysis, &korean(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
}

#[test]
fn the_korean_particles_carry_the_case_they_mark() {
    // A particle is read for what it says, and the table says it: 가 is the
    // nominative, 을 the accusative, 에 the dative. The subject's and object's
    // own words are not asked for a case, because Korean writes none on them.
    let profile = LanguageProfile::korean();
    let case_of = |particle: &str| {
        profile
            .case_marking
            .marker(particle)
            .unwrap_or_else(|| panic!("{particle:?} is a Korean particle"))
            .clone()
    };
    assert_eq!(case_of("가").feature, feature("Case=Nom"));
    assert_eq!(case_of("가").relation, Some(UniversalRelation::Nsubj));
    assert_eq!(case_of("이").feature, feature("Case=Nom"));
    assert_eq!(case_of("이").relation, Some(UniversalRelation::Nsubj));
    assert_eq!(case_of("을").feature, feature("Case=Acc"));
    assert_eq!(case_of("을").relation, Some(UniversalRelation::Obj));
    assert_eq!(case_of("를").feature, feature("Case=Acc"));
    assert_eq!(case_of("를").relation, Some(UniversalRelation::Obj));
    assert_eq!(case_of("에").feature, feature("Case=Dat"));
    assert_eq!(case_of("을").own, UniversalRelation::Case);
    // Every particle is a word of its own, an adposition.
    assert_eq!(case_of("가").upos, UPos::Adp);
    // The topic particle is not a role, so it is not in the table: a phrase
    // marked 은/는 is placed by where it stands.
    assert!(profile.case_marking.marker("는").is_none());
    assert!(profile.case_marking.marker("은").is_none());
    // And Korean's table is not Japanese's, in either direction: が is not a
    // Korean particle and 가 is not a Japanese one.
    assert!(profile.case_marking.marker("が").is_none());
    assert!(
        LanguageProfile::japanese()
            .case_marking
            .marker("가")
            .is_none()
    );
    assert!(
        LanguageProfile::english()
            .case_marking
            .marker("가")
            .is_none()
    );
}

#[test]
fn a_korean_clause_is_verb_final_and_spaced() {
    let profile = LanguageProfile::korean();
    // Korean is read the way Japanese is -- the predicate last, the roles from
    // the particles -- and written the way English mostly is: words apart, but
    // in a script with no capital.
    assert_eq!(profile.clause_order, ClauseOrder::VerbLast);
    assert_eq!(ClauseOrder::of(&profile), ClauseOrder::VerbLast);
    assert!(profile.orthography.separates());
    assert!(!profile.orthography.cased);
    // Where the dependents stand: before the predicate, the particle after its
    // noun.
    use uast_core::Side;
    let key = |relation: &str| profile.order.key(&synthetic(relation), None).0;
    assert_eq!(key("nsubj"), Side::Before);
    assert_eq!(key("obj"), Side::Before);
    assert_eq!(key("case"), Side::After);
    // Unlike Japanese's, a coordinating particle follows the noun it joins.
    assert_eq!(key("cc"), Side::After);
    // Nothing agrees, nothing is inflected by rule, no noun is given a case,
    // and no relative pronoun opens a relative clause.
    assert!(profile.agreement.marked.is_empty());
    assert!(profile.agreement.relations.is_empty());
    assert!(profile.inflects.contains(&uast_core::FeatureName::TENSE));
    assert!(profile.inflects.contains(&uast_core::FeatureName::MOOD));
    assert!(profile.case.is_empty());
    assert!(profile.relatives.is_empty());
    assert!(profile.suffixes.is_empty());
    assert!(profile.fusions.is_empty());
    assert_eq!(profile.null_subject, NullSubject::Always);
}

#[test]
fn a_korean_clause_may_drop_its_subject() {
    // Korean drops the subject when the context has already said it: the
    // clause still reads as a tree, the verb is still its root, and the object
    // keeps its particle.
    let catalog = Catalog::seed_korean();
    let profile = LanguageProfile::korean();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse("책 을 읽는다.", &korean())
        .expect("a subject may be left out");
    analysis.check().expect("a tree");
    assert_eq!(
        role(&analysis, "책"),
        (UniversalRelation::Obj, Some("읽는다".to_string()))
    );
    assert_eq!(
        role(&analysis, "을"),
        (UniversalRelation::Case, Some("책".to_string()))
    );
    let written = Realizer::new(&catalog)
        .realize(&analysis, &korean(), &profile)
        .expect("it writes");
    assert_eq!(written.text, "책 을 읽는다.");
}

#[test]
fn a_tree_written_by_hand_is_written_as_the_words_it_names() {
    // The realizer writes what the tree gives it, word by word: a particle is
    // a word of its own in this seed, and a form the lexicon does not list is
    // refused by name rather than guessed. 읽는다 is a listed form of 읽다.
    let catalog = Catalog::seed_korean();
    let profile = LanguageProfile::korean();
    let analysis = DependencyAnalysis::from_conllu(concat!(
        "1\t아이\t아이\tNOUN\t_\t_\t3\tnsubj\t_\t_\n",
        "2\t가\t가\tADP\t_\t_\t1\tcase\t_\t_\n",
        "3\t책\t책\tNOUN\t_\t_\t5\tobj\t_\t_\n",
        "4\t을\t을\tADP\t_\t_\t3\tcase\t_\t_\n",
        // 읽는다 is the plain present, so the word carries the feature that
        // selects it; without one the realizer writes the citation form.
        "5\t읽는다\t읽다\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n",
        "6\t.\t.\tPUNCT\t_\t_\t5\tpunct\t_\t_\n",
    ))
    .expect("a well-formed analysis");
    analysis.check().expect("a tree");
    let written = Realizer::new(&catalog)
        .realize(&analysis, &korean(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
    // A form the lexicon has no entry for is an error, not a guess.
    let unlisted = DependencyAnalysis::from_conllu(concat!(
        "1\t아이\t아이\tNOUN\t_\t_\t2\tnsubj\t_\t_\n",
        "2\t본다\t보\tVERB\t_\t_\t0\troot\t_\t_\n",
    ))
    .expect("a well-formed analysis");
    assert!(
        Realizer::new(&catalog)
            .realize(&unlisted, &korean(), &profile)
            .is_err()
    );
}

#[test]
fn the_seed_lists_what_the_reader_asks_it_for() {
    // Korean writes its words apart, so a piece of its text is a token and no
    // segmenter has to rejoin one. The layer it would need is a splitter -- one
    // that read 아이가 as 아이 and 가 -- and this crate has none, so the seed is
    // the place the words are, and each is listed as the reader will ask.
    let catalog = Catalog::seed_korean();
    let tokens: Vec<&str> = catalog
        .lexicon
        .iter()
        .map(|entry| entry.headword.as_str())
        .collect();
    for token in ["아이", "가", "책", "을", "읽다"] {
        assert!(tokens.contains(&token), "{token}");
    }
    // The josa is written against its noun in Korean, and the token the reader
    // would ask for is not in the lexicon: the sentence as Korean spells it is
    // a known limit, not an accident of this seed.
    assert!(!tokens.contains(&"아이가"));
    assert!(!tokens.contains(&"책을"));
}

#[test]
fn the_korean_seed_names_its_language() {
    let catalog = Catalog::seed_korean();
    assert_eq!(catalog.languages.len(), 1);
    assert_eq!(catalog.languages[0].code.as_str(), "ko");
    assert_eq!(
        catalog.languages[0].family,
        uast_core::LanguageFamily::Koreanic
    );

    let built = Catalog::seed_korean().with_languages();
    assert_eq!(built.languages.len(), 1);
    assert_eq!(built.languages[0].code.as_str(), "ko");
    // The record comes from the lexicon when the seed's own is set aside.
    let rebuilt = Catalog {
        languages: Vec::new(),
        ..Catalog::seed_korean()
    }
    .with_languages();
    assert_eq!(rebuilt.languages.len(), 1);
    assert_eq!(rebuilt.languages[0].code.as_str(), "ko");
}

#[test]
fn a_korean_sentence_round_trips_through_its_lexicon_as_a_file() {
    // A seed is data: it goes to JSON, comes back, and reads and writes the
    // same sentence.
    let catalog = Catalog::seed_korean();
    let json = catalog.to_json().expect("it writes");
    let back = Catalog::from_json(&json).expect("it reads");
    assert_eq!(back, catalog);
    let profile = LanguageProfile::korean();
    let analysis = Chunker::new(&back, &profile)
        .analyse(SENTENCE, &korean())
        .expect("it reads");
    let written = Realizer::new(&back)
        .realize(&analysis, &korean(), &profile)
        .expect("it writes");
    assert_eq!(written.text, SENTENCE);
}

/// A subject marks itself with 가 and leaves the object bare: the noun before
/// a lexical verb is still that verb's object. Only a copula takes the noun
/// before it as what it says of the subject.
#[test]
fn an_unmarked_object_is_still_the_object() {
    let catalog = Catalog::seed_korean();
    let profile = LanguageProfile::korean();
    let analysis = Chunker::new(&catalog, &profile)
        .analyse("아이 가 책 읽는다.", &korean())
        .expect("it reads");
    analysis.check().expect("a tree");
    assert_eq!(
        role(&analysis, "책").0,
        UniversalRelation::Obj,
        "{}",
        analysis.to_conllu()
    );
    assert_eq!(role(&analysis, "아이").0, UniversalRelation::Nsubj);
}
