//! Every clause of the round-trip corpus, read and written back.
//!
//! Reading proves the tree holds the text; writing proves the profile and the
//! lexicon hold the language. A language's round trip is its own file, and the
//! tests here are the contract every one of them meets: the text comes back
//! unchanged, the analysis is a well-formed tree, and the same sentence read
//! twice is written twice the same way.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::lexicon::lexicon;
use corpus::{read_and_check, round_trip_files, seed, texts, try_round_trip};

#[test]
fn every_supported_language_has_a_round_trip_file() {
    let files: Vec<&str> = round_trip_files().iter().map(|(_, file)| *file).collect();
    let languages: Vec<&str> = corpus::supported().iter().map(|entry| entry.tag).collect();
    let from_files: Vec<&str> = round_trip_files().iter().map(|(tag, _)| *tag).collect();
    assert_eq!(
        languages, from_files,
        "the round-trip corpus and the supported languages disagree"
    );
    for (tag, file) in round_trip_files() {
        assert_eq!(
            file,
            format!("{tag}-rt.txt"),
            "the round-trip file of {tag} is not named for it"
        );
        assert!(
            files.contains(&file),
            "the round-trip file {file} is listed twice"
        );
    }
}

#[test]
fn every_clause_of_every_language_is_written_back_as_it_was_read() {
    let mut clauses = 0;
    for (code, file) in round_trip_files() {
        let catalog = lexicon(code);
        let (_, profile) = seed(code).expect("a supported language");
        let lines = texts(file);
        assert!(
            !lines.is_empty(),
            "{code}'s round-trip file holds no clause"
        );
        for source in lines {
            // The text the clause is written in must also read as that
            // language's tree: a round trip through a reader that cannot find
            // the sentence would pass over nothing.
            read_and_check(code, source);
            let written = try_round_trip(&catalog, &profile, code, source)
                .unwrap_or_else(|error| panic!("{code} cannot read {source:?}: {error}"));
            assert_eq!(written, source, "{code} wrote {source:?} differently");
            clauses += 1;
        }
    }
    // A guard against a file losing its lines.
    assert!(
        clauses >= 30,
        "the round-trip corpus holds {clauses} clauses; the files must hold at least 30"
    );
}

#[test]
fn a_round_trip_is_written_the_same_way_twice() {
    for (code, file) in round_trip_files() {
        let catalog = lexicon(code);
        let (_, profile) = seed(code).expect("a supported language");
        for source in texts(file) {
            let first = try_round_trip(&catalog, &profile, code, source).expect("it reads");
            let second = try_round_trip(&catalog, &profile, code, source).expect("it reads");
            assert_eq!(first, second, "{code}: {source:?}");
        }
    }
}

#[test]
fn a_round_trip_carries_the_language_its_catalog_names() {
    // The corpus lexicon is a catalog of one language, and it detects that
    // language: a lexicon that could not name its own clauses would make a
    // round trip through a language nothing knows.
    for (code, file) in round_trip_files() {
        let catalog = lexicon(code);
        for source in texts(file) {
            let analysis =
                uast_natural_language::NaturalLanguageParser::parse_with(&catalog, source);
            assert_eq!(
                analysis
                    .best()
                    .map(|hypothesis| hypothesis.tag().as_str().to_string()),
                Some(code.to_string()),
                "{code}: {source:?} is detected as {:?}",
                analysis
                    .hypotheses
                    .iter()
                    .map(|hypothesis| hypothesis.tag().as_str().to_string())
                    .collect::<Vec<_>>()
            );
        }
    }
}
