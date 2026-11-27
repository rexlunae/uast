//! Builds a generation lexicon from a CoNLL-U treebank and writes it as JSON.
//!
//! ```sh
//! cargo run -q --example build_lexicon -- train.conllu en lexicon.json
//! ```
//!
//! Every lemma the treebank uses is written with the forms it recorded and the
//! features they carried, which is what a `Realizer` needs and what no
//! hand-written dictionary in this repository can be. A treebank's licence
//! travels with the file it came from: check it before shipping the JSON.

use std::fs;

use uast_core::{DependencyAnalysis, LanguageTag};
use uast_natural_language::Catalog;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let input = args.next().expect("a conllu file");
    let language: LanguageTag = args.next().expect("a language").parse()?;
    let output = args.next().expect("an output path");

    let text = fs::read_to_string(&input)?;
    let mut analyses = Vec::new();
    let mut unreadable = 0;
    for block in text.split("\n\n") {
        if block.trim().is_empty() {
            continue;
        }
        match DependencyAnalysis::from_conllu(block) {
            Ok(analysis) if !analysis.words.is_empty() => analyses.push(analysis),
            _ => unreadable += 1,
        }
    }

    // The catalog names the languages its lexicon is in, so the file is one a
    // reader can detect with: a lexicon whose words say nothing about their
    // language cannot say what language a sentence is.
    let catalog = Catalog::learned(&analyses, &language).with_languages();
    fs::write(&output, serde_json::to_string_pretty(&catalog)?)?;
    println!(
        "{}: {} sentences read, {unreadable} skipped, {} lemmas written to {output}",
        input,
        analyses.len(),
        catalog.lexicon.len()
    );
    Ok(())
}
