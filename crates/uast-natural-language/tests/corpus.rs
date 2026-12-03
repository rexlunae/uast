//! A small English corpus with gold clause and phrase structure.
//!
//! The clause reader is meant to recover clauses and phrases as tree nodes. To
//! check that, it needs sentences whose structure is already agreed -- not
//! guesses. Each sentence here is Universal Dependencies CoNLL-U, so the heads
//! and relations are a gold standard, and the expected clause and phrase spans
//! are read out of exactly that structure.
//!
//! The corpus is deliberately small and hand-checked. It is a measurement, not
//! a corpus: each entry exercises one construction the reader must handle, and
//! the file's header names which.

use uast_core::{DependencyAnalysis, DependencyRelation, UniversalRelation};

/// The fixture, embedded so the test cannot drift from what is shipped.
const CORPUS: &str = include_str!("fixtures/english-clauses.conllu");

/// One sentence of the corpus: its id, its analysis, and the sentence text.
struct Sentence {
    id: String,
    text: String,
    analysis: DependencyAnalysis,
}

fn sentences() -> Vec<Sentence> {
    CORPUS
        .split("\n\n")
        .map(str::trim)
        .filter(|block| !block.is_empty())
        .map(|block| {
            let id = block
                .lines()
                .find_map(|line| line.strip_prefix("# sent_id = "))
                .expect("every block names itself")
                .to_string();
            let text = block
                .lines()
                .find_map(|line| line.strip_prefix("# text = "))
                .expect("every block states its text")
                .to_string();
            let mut analysis = DependencyAnalysis::from_conllu(block)
                .unwrap_or_else(|error| panic!("{id}: {error}"));
            // Binding the words to the text proves the `# text` line and the
            // tokens agree, and gives every word the span a reader needs.
            analysis
                .align(&text, 0)
                .unwrap_or_else(|error| panic!("{id}: {error}"));
            Sentence { id, text, analysis }
        })
        .collect()
}

/// The relations that head a clause: a word bearing one of these is a clause's
/// predicate, so the clause is the subtree rooted at it.
fn heads_a_clause(relation: &DependencyRelation) -> bool {
    matches!(
        relation.relation,
        UniversalRelation::Root
            | UniversalRelation::Conj
            | UniversalRelation::Advcl
            | UniversalRelation::Acl
            | UniversalRelation::Ccomp
            | UniversalRelation::Xcomp
            | UniversalRelation::Csubj
    )
}

/// The span of the subtree rooted at word `index`, found by walking the words
/// the analysis keeps. Returns `None` when the subtree is not contiguous in the
/// text, which is the case a spine node cannot express (INV-2).
fn subtree_span(
    analysis: &DependencyAnalysis,
    text: &str,
    index: usize,
) -> Option<uast_core::Span> {
    let mut members = Vec::new();
    collect_subtree(analysis, index, &mut members);
    let mut spans: Vec<(usize, usize)> = members
        .into_iter()
        .map(|word| {
            let span = word
                .span
                .unwrap_or_else(|| panic!("{:?} was not aligned", word.form));
            (span.start as usize, span.end as usize)
        })
        .collect();
    spans.sort();
    let (first_start, _) = *spans.first()?;
    let (_, last_end) = *spans.last()?;
    // Contiguous: consecutive members must be adjacent, separated only by the
    // white space the spine puts between them -- never by another word. An
    // earlier version tested only that the gap held no non-white-space text,
    // which is true of every gap between words and so passed everything.
    let mut cursor = first_start;
    let mut covered_any = false;
    for (start, end) in spans {
        // Only white space may lie between consecutive members. Anything else
        // is another word's text, which means the clause is not contiguous.
        if covered_any && start > cursor && !text[cursor..start].trim().is_empty() {
            return None;
        }
        cursor = cursor.max(end);
        covered_any = true;
    }
    let _ = covered_any;
    uast_core::Span::new(first_start as u64, last_end as u64)
}

fn collect_subtree<'a>(
    analysis: &'a DependencyAnalysis,
    index: usize,
    members: &mut Vec<&'a uast_core::SyntacticWord>,
) {
    members.push(&analysis.words[index]);
    for child in analysis.dependents(index) {
        collect_subtree(analysis, child, members);
    }
}

#[test]
fn every_sentence_is_a_well_formed_dependency_tree() {
    let all = sentences();
    assert_eq!(all.len(), 12, "the corpus is twelve sentences");
    for sentence in &all {
        sentence
            .analysis
            .check()
            .unwrap_or_else(|error| panic!("{}: {error}", sentence.id));
        assert!(
            sentence.analysis.words.len() >= 3,
            "{}: too short to exercise structure",
            sentence.id
        );
    }
}

#[test]
fn the_corpus_covers_the_constructions_the_reader_must_handle() {
    let all = sentences();
    let has = |id: &str| all.iter().any(|sentence| sentence.id == id);
    for id in [
        // One clause, one phrase.
        "simple-intransitive",
        // Phrases: NP with an adjective, PP, AdvP, coordinated NPs.
        "adjective-in-subject",
        "prepositional-phrase",
        "adverb-modifier",
        "coordinate-noun-phrases",
        // A clause nested inside a phrase.
        "relative-clause",
        // Clauses at the same level, and a subordinate clause.
        "coordinate-clauses",
        "adverbial-clause",
    ] {
        assert!(has(id), "the corpus must include {id}");
    }
}

#[test]
fn clauses_are_derivable_from_the_gold_structure() {
    // The expected clause spans of a sentence are the subtrees of the words
    // that head a clause. This is the property the reader is checked against:
    // every one of these must be a contiguous span, or the clause cannot be a
    // tree node at all, and the corpus would be asking for something the spine
    // cannot express (INV-2).
    for sentence in sentences() {
        let mut clauses = 0;
        for (index, word) in sentence.analysis.words.iter().enumerate() {
            if !heads_a_clause(&word.relation) {
                continue;
            }
            clauses += 1;
            let span = subtree_span(&sentence.analysis, &sentence.text, index)
                .unwrap_or_else(|| panic!("{}: no span for {:?}", sentence.id, word.form));
            assert!(
                span.end - span.start > 0,
                "{}: {:?} has an empty span",
                sentence.id,
                word.form
            );
            assert!(
                (span.end as usize) <= sentence.text.len(),
                "{}: clause span exceeds the text",
                sentence.id
            );
        }
        assert!(clauses >= 1, "{}: no clause at all", sentence.id);
    }
}

#[test]
fn multi_clause_sentences_have_the_clause_counts_they_claim() {
    let counts: Vec<(String, usize)> = sentences()
        .into_iter()
        .map(|sentence| {
            let count = sentence
                .analysis
                .words
                .iter()
                .filter(|word| heads_a_clause(&word.relation))
                .count();
            (sentence.id, count)
        })
        .collect();
    let get = |id: &str| {
        counts
            .iter()
            .find(|(name, _)| name == id)
            .map(|(_, count)| *count)
            .unwrap_or_else(|| panic!("missing {id}"))
    };
    // Two clauses: coordinated, and main plus subordinate.
    assert_eq!(get("coordinate-clauses"), 2);
    assert_eq!(get("adverbial-clause"), 2);
    assert_eq!(get("two-clauses-one-adverb"), 2);
    // The relative clause is nested: main clause plus the relative.
    assert_eq!(get("relative-clause"), 2);
    // A simple sentence has one.
    assert_eq!(get("simple-intransitive"), 1);
}

#[test]
fn every_relation_in_the_corpus_survives_a_round_trip() {
    // A relation written to text and read back must be the same relation, or a
    // reader cannot report what it found in a form a consumer can store.
    for sentence in sentences() {
        for word in &sentence.analysis.words {
            let written = word.relation.to_string();
            let read: DependencyRelation = written
                .parse()
                .unwrap_or_else(|error| panic!("{}: {error}", sentence.id));
            assert_eq!(
                read, word.relation,
                "{}: {:?} round-trips as {written:?}",
                sentence.id, word.form
            );
        }
    }
}

#[test]
fn every_word_sits_inside_its_sentence() {
    for sentence in sentences() {
        for word in &sentence.analysis.words {
            let span = word
                .span
                .unwrap_or_else(|| panic!("{}: {:?} was not aligned", sentence.id, word.form));
            assert!(
                (span.end as usize) <= sentence.text.len(),
                "{}: {:?} runs past the text",
                sentence.id,
                word.form
            );
            assert!(
                sentence.text[span.start as usize..span.end as usize] == word.form,
                "{}: {:?} does not match the text it spans",
                sentence.id,
                word.form
            );
        }
    }
}

#[test]
fn the_contiguity_check_rejects_a_clause_split_by_another_word() {
    // A guard on the guard. `clauses_are_derivable_from_the_gold_structure` is
    // only worth something if `subtree_span` refuses a subtree another word
    // interrupts -- an earlier version of it accepted everything.
    //
    // Here `dog` governs `barked` and `loudly`, but not `ran`; `ran` is the
    // root. Word order puts `ran` between nothing and nothing, so instead the
    // interruption is made by `quickly`, which belongs to `ran` and sits
    // between `dog`'s two dependents.
    let block = "# text = The dog quickly barked loudly ran\n\
1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
2\tdog\tdog\tNOUN\t_\tNumber=Sing\t7\tnsubj\t_\t_\n\
3\tquickly\tquickly\tADV\t_\t_\t7\tadvmod\t_\t_\n\
4\tbarked\tbark\tVERB\t_\tTense=Past\t2\tacl:relcl\t_\t_\n\
5\tloudly\tloudly\tADV\t_\t_\t2\tadvmod\t_\t_\n\
6\tran\trun\tVERB\t_\tTense=Past\t2\tacl\t_\t_\n\
7\tleft\tleave\tVERB\t_\tTense=Past\t0\troot\t_\t_\n";
    let text = "The dog quickly barked loudly ran left";
    let mut analysis = DependencyAnalysis::from_conllu(block).expect("a well-formed analysis");
    analysis.align(text, 0).expect("aligned");
    // `dog` (index 1) heads barked, loudly and ran, which are words 4, 5 and 6;
    // `quickly` (word 3) belongs to `left` and sits inside that range, so the
    // subtree is not contiguous.
    assert_eq!(subtree_span(&analysis, text, 1), None);
}
