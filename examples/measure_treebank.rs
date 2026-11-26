//! Realizes a Universal Dependencies treebank and reports how close it comes.
//!
//! ```sh
//! cargo run -q --example measure_treebank -- /tmp/en_ewt-ud-dev.conllu en
//! ```
//!
//! The lexicon is learned from the first 70% of the file and the rest is
//! written back, so the forms measured are ones the lexicon did not see. Pass
//! a fourth word, `learn`, to take the order table from the training sentences
//! instead of the hand-written profile, and compare the two numbers.

use std::fs;

use uast_core::{DependencyAnalysis, LanguageTag, Linearization};
use uast_natural_language::{Catalog, LanguageProfile, Realizer};

/// The readable sentences of a treebank file, and how many did not read.
fn read(path: &str) -> Result<(Vec<DependencyAnalysis>, usize), Box<dyn std::error::Error>> {
    let text = fs::read_to_string(path)?;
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
    Ok((analyses, unreadable))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).expect("a conllu file");
    let language: LanguageTag = std::env::args().nth(2).expect("a language").parse()?;
    let train = std::env::args().nth(3);
    let mut profile = if language.as_str().starts_with("es") {
        LanguageProfile::spanish()
    } else {
        LanguageProfile::english()
    };
    let learn_order = std::env::args().nth(4).is_some_and(|word| word == "learn");

    let (analyses, unreadable) = read(&path)?;

    // With a train file, the lexicon is learned from it and everything here is
    // held out; without one, 70% of this file trains and the rest is held out.
    let split = analyses.len() * 7 / 10;
    let (learned, held) = match &train {
        Some(train) => (read(train)?.0, analyses),
        None => (analyses[..split].to_vec(), analyses[split..].to_vec()),
    };
    if learn_order {
        profile.order = Linearization::learned(&learned);
    }
    let catalog = Catalog::learned(&learned, &language);
    let realizer = Realizer::new(&catalog);

    let (mut sentences, mut order_ok, mut words, mut form_ok, mut failures) = (0, 0, 0, 0, 0);
    let mut order_moves = 0usize;
    for analysis in &held {
        sentences += 1;
        let order = profile
            .order
            .order(analysis)
            .expect("a treebank sentence is a tree");
        if order.iter().copied().eq(0..analysis.words.len()) {
            order_ok += 1;
        } else {
            order_moves += 1;
        }
        match realizer.realize(analysis, &language, &profile) {
            Ok(realized) => {
                for (position, &word) in order.iter().enumerate() {
                    let span = realized.spans[position];
                    let written = &realized.text[span.start as usize..span.end as usize];
                    words += 1;
                    if written.eq_ignore_ascii_case(&analysis.words[word].form) {
                        form_ok += 1;
                    }
                }
            }
            Err(_) => failures += 1,
        }
    }

    println!(
        "{path}: {sentences} held out, {unreadable} unreadable; order as written {:.1}% ({order_moves} moved), forms {:.1}% of {words}, sentences with a missing form {failures}",
        100.0 * order_ok as f64 / sentences as f64,
        100.0 * form_ok as f64 / words as f64,
    );
    Ok(())
}
