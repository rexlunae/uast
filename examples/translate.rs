//! Translating human text through the tree, English into Spanish.
//!
//! The phrase table stands in for a translation model: real translation is a
//! model's job, and the point here is the pipeline around it -- the sentence is
//! the unit, the tree's own tokens are the words, punctuation is a token like
//! any other, and the result is read back as a tree in the target language.
//!
//! ```sh
//! cargo run --example translate
//! ```

use uast_grammar::{
    DiscourseParser, LanguageBearing, NodeId, NodeType, TokenKind, Tree, leaf_text,
};

/// Stands in for a translation model. Longest match first, so that a phrase can
/// become words in another order: "the cat" is one unit, "on the mat" another.
const PHRASES: &[(&str, &str)] = &[
    ("the cat", "el gato"),
    ("on the mat", "en la alfombra"),
    ("sat", "se sentó"),
    ("the", "el"),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = "The cat sat on the mat.";
    let english = DiscourseParser::parse(source, &"en".parse()?)?;
    assert_eq!(leaf_text(&english, source), source, "no byte is lost");

    let translation = translate(source, &english);

    // The point of the example: the translation is a tree in the target
    // language, segmented and checked the way an original is.
    let spanish = DiscourseParser::parse(&translation, &"es".parse()?)?;
    assert_eq!(spanish.natural_language()?, Some("es".parse()?));
    assert_eq!(sentences(&spanish), sentences(&english));

    println!("source:      {source}");
    println!("translation: {translation}");
    Ok(())
}

/// `source` read as `english`, translated sentence by sentence.
fn translate(source: &str, english: &Tree) -> String {
    let (words, stop) = words_and_stop(english, source);

    // Greedy longest match over up to three words; a word the table does not
    // know is passed through rather than dropped.
    let mut pieces: Vec<&str> = Vec::new();
    let mut at = 0;
    while at < words.len() {
        match longest_match(&words, at) {
            Some((width, phrase)) => {
                pieces.push(phrase);
                at += width;
            }
            None => {
                pieces.push(words[at]);
                at += 1;
            }
        }
    }

    // Case and the full stop are the target language's, not the table's.
    let mut translated = pieces.join(" ");
    let mut chars = translated.chars();
    let first = chars
        .next()
        .expect("a sentence has a first word")
        .to_uppercase()
        .to_string();
    translated = first + chars.as_str();
    translated.push_str(stop.unwrap_or(""));
    translated
}

/// The sentence's words, in order, and the symbol it ends with.
fn words_and_stop<'a>(tree: &Tree, source: &'a str) -> (Vec<&'a str>, Option<&'a str>) {
    let tokens: Vec<&str> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == NodeType::TOKEN)
        .map(|id| text(tree, source, id))
        .collect();
    let words = tokens
        .iter()
        .copied()
        .filter(|token| TokenKind::of_text(token) == TokenKind::Word)
        .collect();
    let stop = tokens
        .last()
        .copied()
        .filter(|token| TokenKind::of_text(token) == TokenKind::Symbol);
    (words, stop)
}

/// The longest phrase of the table starting at `at`, with how many words it
/// covers.
fn longest_match(words: &[&str], at: usize) -> Option<(usize, &'static str)> {
    (1..=3).rev().find_map(|width| {
        let phrase = words.get(at..at + width)?.join(" ").to_lowercase();
        PHRASES
            .iter()
            .find(|(from, _)| *from == phrase)
            .map(|(_, to)| (width, *to))
    })
}

/// The text of the node at `id`, read from its span.
fn text<'a>(tree: &Tree, source: &'a str, id: NodeId) -> &'a str {
    let span = tree.node(id).span;
    &source[span.start as usize..span.end as usize]
}

/// How many sentences a tree is segmented into.
fn sentences(tree: &Tree) -> usize {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == NodeType::SENTENCE)
        .count()
}
