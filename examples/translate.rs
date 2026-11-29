//! Translating human text through the tree, English into Spanish.
//!
//! The phrase table stands in for a translation model: real translation is a
//! model's job, and the point here is the pipeline around it -- the sentence is
//! the unit, the tree's own tokens are the words, punctuation is a token like
//! any other, and the result is read back as a tree in the target language.
//!
//! The hop between languages is a tree operation, which the same words show:
//! [`Translator::translate`] takes the analysis and gives one back, and the
//! words of the sentence are what the model's table replaces.
//!
//! ```sh
//! cargo run --example translate
//! ```

use uast_grammar::{
    Catalog, DependencyAnalysis, DiscourseParser, LanguageBearing, LanguageProfile, LanguageTag,
    NodeId, NodeType, TokenKind, Translator, Tree, leaf_text,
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

    // And the hop itself is a tree: the sentence's words as an analysis, moved
    // into Spanish by the translator the phrase table drives, then written by
    // the realizer -- so what the example prints last comes from the tree
    // path, not from a string join.
    let words = sentence(source, &english);
    let translator = Translator::new()
        .in_profile(&tag("en"), LanguageProfile::english())
        .in_profile(&tag("es"), LanguageProfile::spanish())
        .say(&tag("en"), &tag("es"), "cat", "gato")
        .say(&tag("en"), &tag("es"), "mat", "alfombra")
        .say(&tag("en"), &tag("es"), "sat", "sentó")
        // A function word is the model's word too: the table is the model, and
        // a word it does not list crosses as it stood.
        .say(&tag("en"), &tag("es"), "the", "el")
        .say(&tag("en"), &tag("es"), "on", "en")
        .say(&tag("en"), &tag("es"), "sit", "sentarse");
    let moved: DependencyAnalysis = translator.translate(&words, &tag("en"), &tag("es"))?;
    moved.check()?;
    assert_eq!(moved.words.len(), words.words.len(), "no word is lost");

    // The target has to be able to write what the hop produced: its lexicon is
    // learned from the tree the hop made, which is the route a language with
    // no hand-written lexicon takes.
    let lexicon = Catalog::learned(std::slice::from_ref(&moved), &tag("es"));
    let written = translator.realize(&lexicon, &words, &tag("en"), &tag("es"))?;

    println!("source:      {source}");
    println!("translation: {translation}");
    println!("hop:         {}", written.text);
    Ok(())
}

fn tag(language: &str) -> LanguageTag {
    language.parse().expect("a language tag")
}

/// The sentence's words as an analysis every word but the first hangs from:
/// the shape the translator takes in, its work being on the words rather than
/// on the clause. The full stop is a word of the sentence like any other, so
/// it crosses the hop with them and is written at the end.
fn sentence(source: &str, tree: &Tree) -> DependencyAnalysis {
    let (words, stop) = words_and_stop(tree, source);
    let mut block = String::new();
    let count = words.len() + usize::from(stop.is_some());
    for (index, form) in words.iter().enumerate() {
        let (head, relation) = if index == 0 { (0, "root") } else { (1, "dep") };
        block.push_str(&format!(
            "{}\t{form}\t{}\tX\t_\t_\t{head}\t{relation}\t_\t_\n",
            index + 1,
            form.to_lowercase()
        ));
    }
    if let Some(stop) = stop {
        block.push_str(&format!("{count}\t{stop}\t_\tPUNCT\t_\t_\t1\tdep\t_\t_\n"));
    }
    DependencyAnalysis::from_conllu(&block).expect("a sentence of one word or more")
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
