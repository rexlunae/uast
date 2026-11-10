//! Formulas found in prose, and read where they are.

use uast_core::{LanguageBearing, LanguageTag, NodeType, Tree};
use uast_natural_language::{DiscourseParser, Embedder};

use crate::{Conventions, FormulaAnalysis, FormulaEmbedder, Interpretation, PolynomialIdentity};

fn found(source: &str) -> Vec<&str> {
    FormulaEmbedder
        .find(source)
        .into_iter()
        .map(|range| &source[range])
        .collect()
}

fn english(source: &str) -> Tree {
    let tag: LanguageTag = "en".parse().unwrap();
    let tree = DiscourseParser::parse_embedding(source, &tag, &FormulaEmbedder).unwrap();
    // Still lossless: the leaves, in order, are the source.
    let mut rebuilt = String::new();
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if node.children.is_empty() {
            rebuilt.push_str(&source[node.span.start as usize..node.span.end as usize]);
        }
    }
    assert_eq!(rebuilt, source);
    tree
}

#[test]
fn tex_delimiters() {
    assert_eq!(
        found(r"Let $x = 1$ and $$y = 2$$, so \(x < y\) and \[x + y = 3\]."),
        ["$x = 1$", "$$y = 2$$", r"\(x < y\)", r"\[x + y = 3\]"]
    );
}

#[test]
fn prices_and_escaped_dollars_are_not_formulas() {
    assert!(found("It costs $5 and $10 today.").is_empty());
    assert!(found(r"An escaped \$x\$ is text.").is_empty());
    assert!(found("A lone $ sign.").is_empty());
    // A price does not reach forward to pair with a later formula.
    assert_eq!(found("Pay $5 and $10, then solve $x$."), ["$x$"]);
}

#[test]
fn an_escaped_closer_does_not_close() {
    assert_eq!(found(r"See \(a \\) b\) here."), [r"\(a \\) b\)"]);
}

#[test]
fn unicode_runs() {
    assert_eq!(found("We know x² + y² = 1 for points."), ["x² + y² = 1"]);
    assert_eq!(found("Take ∀ε>0 ∃δ>0 here."), ["∀ε>0 ∃δ>0"]);
    assert_eq!(found("So x = 2."), ["x = 2"]);
    assert_eq!(found("Its area is πr²."), ["πr²"]);
    assert_eq!(found("Then sin x ≤ 1, always."), ["sin x ≤ 1"]);
    assert_eq!(found("(where n ≥ 1)"), ["n ≥ 1"]);
}

#[test]
fn prose_that_is_not_a_formula() {
    for source in [
        "I have a cat.",
        "Meet on 2026-11-09 at 3.",
        "C++ and C# are languages.",
        "Η γάτα κάθεται.",
        "Use e.g. this one.",
        "A ratio of 1/2 is fine.",
    ] {
        assert!(found(source).is_empty(), "{source}: {:?}", found(source));
    }
}

#[test]
fn a_sentence_holds_its_formula() {
    let source = "The circle is $x^2 + y^2 = 1$. Its area is πr².";
    let tree = english(source);
    let formulas = Interpretation::formulas(&tree);
    assert_eq!(formulas.len(), 2);
    let languages: Vec<String> = formulas
        .iter()
        .map(|&id| tree.language_of(id).unwrap().to_string())
        .collect();
    assert_eq!(languages, ["code:latex", "code:unicodemath"]);
    for &formula in &formulas {
        let sentence = tree.parent_of(formula).unwrap();
        assert_eq!(tree.node(sentence).node_type, NodeType::SENTENCE);
    }
    // The words around a formula keep the text's language.
    assert_eq!(tree.source_language().unwrap().unwrap().to_string(), "en");
    let meanings: Vec<String> = formulas
        .iter()
        .map(|&id| {
            Interpretation::of_formula(&tree, id, &Conventions::default())
                .expression()
                .to_string()
        })
        .collect();
    assert_eq!(
        meanings,
        [
            "eq(plus(power(x, 2), power(y, 2)), 1)",
            "times(pi, power(r, 2))"
        ]
    );
}

#[test]
fn no_sentence_boundary_falls_inside_a_formula() {
    let source = "We have $x = 1.5$. Next, $a. b$ is odd.";
    let tree = english(source);
    let sentences: Vec<&str> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == NodeType::SENTENCE)
        .map(|id| {
            let span = tree.node(id).span;
            &source[span.start as usize..span.end as usize]
        })
        .collect();
    assert_eq!(sentences, ["We have $x = 1.5$.", "Next, $a. b$ is odd."]);
}

#[test]
fn a_stated_identity_is_checked() {
    let source = "Recall that (a+b)² = a² + 2ab + b² always holds.";
    let tree = english(source);
    let [formula] = Interpretation::formulas(&tree)[..] else {
        panic!("one formula");
    };
    let meaning = Interpretation::of_formula(&tree, formula, &Conventions::default());
    assert_eq!(
        FormulaAnalysis::of(meaning.expression()).identity(),
        Some(&PolynomialIdentity::Holds)
    );
}

#[test]
fn without_an_embedder_the_text_is_words() {
    let tag: LanguageTag = "en".parse().unwrap();
    let tree = DiscourseParser::parse("So $x = 1$.", &tag).unwrap();
    assert!(Interpretation::formulas(&tree).is_empty());
}

proptest::proptest! {
    #[test]
    fn any_prose_reads_losslessly(source in r"[a-z0-9 $=+<>^_().,²∀∃∈≤\\\n]{0,60}") {
        let tag: LanguageTag = "en".parse().unwrap();
        let tree = DiscourseParser::parse_embedding(&source, &tag, &FormulaEmbedder).unwrap();
        let mut rebuilt = String::new();
        for id in tree.pre_order_ids() {
            let node = tree.node(id);
            if node.children.is_empty() {
                rebuilt.push_str(&source[node.span.start as usize..node.span.end as usize]);
            }
        }
        proptest::prop_assert_eq!(rebuilt, source);
        for formula in Interpretation::formulas(&tree) {
            let _ = Interpretation::of_formula(&tree, formula, &Conventions::default());
        }
    }
}
