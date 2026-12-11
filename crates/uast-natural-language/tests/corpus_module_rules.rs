//! What every module-level rule of the corpus is for one language, and for
//! all of them at once.
//!
//! The crate's own tests state the tree's rules on sentences written for the
//! test that states them. These are the same rules over a file of a language's
//! corners, and over paths the corpus does not otherwise take: an embedded
//! language inside a sentence, a stream read in pieces, and the JSON form of
//! an analysis read back.

mod nl_corpus;

use nl_corpus as corpus;

use std::ops::Range;

use corpus::{manifest, read_and_check, texts};
use uast_core::{LanguageBearing, LanguageTag, NodeType, SourceLanguage, Tree};
use uast_natural_language::{Catalog, DiscourseParser, Embedder, NaturalLanguageParser};

/// A part between parentheses, read as the language it is given.
struct Parenthesised(&'static str);

impl Embedder for Parenthesised {
    fn find(&self, source: &str) -> Vec<Range<usize>> {
        let mut parts = Vec::new();
        let mut start = None;
        for (at, character) in source.char_indices() {
            match character {
                '(' if start.is_none() => start = Some(at),
                ')' => {
                    if let Some(from) = start.take() {
                        parts.push(from..at + 1);
                    }
                }
                _ => {}
            }
        }
        parts
    }

    fn read(&self, text: &str) -> Option<Tree> {
        DiscourseParser::parse(text, &self.0.parse::<LanguageTag>().expect("a tag")).ok()
    }
}

#[test]
fn a_part_of_a_sentence_written_in_another_language_is_a_subtree_with_its_own_language() {
    // Spec 0001 §4.3: the embedded part is grafted where it is written, with
    // its own `language`, and the sentence that holds it is still lossless.
    let source = "The colour is grey (le chat est gris).";
    let tree = DiscourseParser::parse_embedding(
        source,
        &"en".parse().expect("a tag"),
        &Parenthesised("fr"),
    )
    .expect("it reads");
    assert_eq!(corpus::tokens(&tree, source).concat(), source);
    let french = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| {
            matches!(
                tree.node(id).source_language(),
                Ok(Some(SourceLanguage::Natural(ref tag))) if tag.as_str() == "fr"
            )
        })
        .count();
    assert_eq!(french, 1, "the parenthesised part is one French subtree");
    // The same text without an embedder has no part at all: the embedder is
    // what makes a part, not the language.
    let plain = DiscourseParser::parse(source, &"en".parse().expect("a tag")).expect("it reads");
    assert_eq!(
        plain
            .pre_order_ids()
            .into_iter()
            .filter(|&id| {
                matches!(
                    plain.node(id).source_language(),
                    Ok(Some(SourceLanguage::Natural(ref tag))) if tag.as_str() == "fr"
                )
            })
            .count(),
        0
    );
}

#[test]
fn a_part_that_would_cross_a_paragraph_break_stays_words() {
    // The embedder finds the parentheses wherever they are; a part that spans
    // a blank line is not grafted, and the text stays lossless.
    let source = "One (two\n\nthree) four.";
    let tree = DiscourseParser::parse_embedding(
        source,
        &"en".parse().expect("a tag"),
        &Parenthesised("fr"),
    )
    .expect("it reads");
    assert_eq!(corpus::tokens(&tree, source).concat(), source);
    assert_eq!(
        corpus::paragraphs(&tree, source).len(),
        2,
        "the blank line is still a paragraph break"
    );
}

#[test]
fn the_json_of_an_analysis_of_any_corpus_text_reads_back_as_the_same_analysis() {
    for entry in manifest() {
        for text in texts(entry.file) {
            let analysis = NaturalLanguageParser::parse_with(Catalog::builtin(), text);
            let json = serde_json::to_string(&analysis).expect("an analysis is serializable");
            let back: uast_core::NaturalLanguageAnalysis =
                serde_json::from_str(&json).expect("an analysis is deserializable");
            assert_eq!(back, analysis, "{}: {text:?}", entry.tag);
        }
    }
}

#[test]
fn a_tree_read_from_the_corpus_is_deterministic_and_has_no_node_outside_its_source() {
    for entry in manifest() {
        for text in texts(entry.file) {
            let tree = read_and_check(entry.tag, text);
            // Every node's span is inside the source, and a parent's span
            // holds its children's. `check` states this; the corpus asserts it
            // over every text rather than one.
            for id in tree.pre_order_ids() {
                let node = tree.node(id);
                assert!(
                    (node.span.start as usize) <= (node.span.end as usize)
                        && (node.span.end as usize) <= text.len(),
                    "{}: a node of {text:?} lies outside its source",
                    entry.tag
                );
                if node.node_type == NodeType::TOKEN {
                    assert!(
                        text.is_char_boundary(node.span.start as usize)
                            && text.is_char_boundary(node.span.end as usize),
                        "{}: a token of {text:?} cuts a character",
                        entry.tag
                    );
                }
            }
        }
    }
}
