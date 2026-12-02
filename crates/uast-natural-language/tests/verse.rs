//! Reading line-structured text: verse, in which a line break is content.
//!
//! The prose reader treats a line break as whitespace and splits sentences with
//! UAX #29, which ends a segment at a line break. For verse that reads each line
//! as its own sentence -- and a verse line is usually a fragment, so a consumer
//! that requires complete sentences reports finding no words to translate.
//!
//! ```text
//! 訳もわからずに              Not knowing why,
//! らんまらんまで 日が暮れる    the day fades to ranma-ranma
//! 張り合うと私も              Compete with me and
//! じゃじゃ馬になっちゃう!      I turn into a wild horse too!
//! ```
//!
//! Here a `Line` is the unit, its clauses are `Clause`s, and the white space
//! that separates runs of lines is the `Stanza`'s.

use uast_core::{LanguageTag, NodeType};
use uast_natural_language::{DiscourseParser, TextForm};

fn japanese() -> LanguageTag {
    "ja".parse().expect("a language tag")
}

/// The verses that motivated this reader.
const VERSE: &str = "訳もわからずに\n\
らんまらんまで 日が暮れる\n\
君と逢ってから\n\
らんまらんまで\n\
ナンダカンダと\n\
すったもんだの世紀末\n\
\n\
なぜもっと静かに\n\
「好きだよ」と言えないの?\n\
張り合うと私も\n\
じゃじゃ馬になっちゃう!";

/// Counts the nodes of `kind` in `tree`.
fn count(tree: &uast_core::Tree, kind: NodeType) -> usize {
    tree.pre_order_ids()
        .into_iter()
        .filter(|id| tree.node(*id).node_type == kind)
        .count()
}

/// The visible text of every node of `kind`, in order.
fn texts(tree: &uast_core::Tree, source: &str, kind: NodeType) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|id| tree.node(*id).node_type == kind)
        .map(|id| {
            let span = tree.node(id).span;
            source[span.start as usize..span.end as usize].to_owned()
        })
        .collect()
}

/// Whether the Token leaves' spans tile `source` exactly, which is what
/// losslessness means here (spec 0001 INV-2).
fn tiles(tree: &uast_core::Tree, source: &str) -> bool {
    let mut cursor = 0u64;
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if node.node_type != NodeType::TOKEN {
            continue;
        }
        if node.span.start != cursor {
            return false;
        }
        cursor = node.span.end;
    }
    cursor == source.len() as u64
}

#[test]
fn verse_lines_are_lines_and_not_sentences() {
    let tree = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse is readable");
    // Ten lines of verse, in two runs separated by a blank line.
    assert_eq!(count(&tree, NodeType::LINE), 10);
    assert_eq!(count(&tree, NodeType::STANZA), 2);
    // A line is the unit, so the prose units are absent: nothing claims a line
    // is a sentence, which is the misreading this reader exists to avoid.
    assert_eq!(count(&tree, NodeType::SENTENCE), 0);
    assert_eq!(count(&tree, NodeType::PARAGRAPH), 0);
}

#[test]
fn each_line_holds_its_own_text() {
    let tree = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse is readable");
    assert_eq!(
        texts(&tree, VERSE, NodeType::LINE),
        vec![
            "訳もわからずに",
            "らんまらんまで 日が暮れる",
            "君と逢ってから",
            "らんまらんまで",
            "ナンダカンダと",
            "すったもんだの世紀末",
            "なぜもっと静かに",
            "「好きだよ」と言えないの?",
            "張り合うと私も",
            "じゃじゃ馬になっちゃう!",
        ]
    );
}

#[test]
fn the_two_stanzas_are_the_two_runs_of_lines() {
    let tree = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse is readable");
    let stanzas = texts(&tree, VERSE, NodeType::STANZA);
    assert_eq!(stanzas.len(), 2);
    assert!(stanzas[0].starts_with("訳もわからずに"));
    assert!(stanzas[0].ends_with("世紀末"));
    assert!(stanzas[1].starts_with("なぜもっと静かに"));
}

#[test]
fn reading_verse_is_lossless() {
    let tree = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse is readable");
    assert!(tiles(&tree, VERSE), "the leaves must tile the source");
    tree.check().expect("a valid tree");
}

#[test]
fn verse_records_its_form_and_language() {
    let tree = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse is readable");
    let root = tree.node(tree.root());
    assert_eq!(
        root.attribute("form"),
        Some(&uast_core::AttributeValue::Text("Verse".into()))
    );
    assert_eq!(
        root.attribute("language"),
        // A bare tag, as for prose: the `natural:` prefix is only for tags
        // that would collide with a legacy grammar name.
        Some(&uast_core::AttributeValue::Text("ja".into()))
    );
}

#[test]
fn a_fragment_is_a_clause_not_a_failed_sentence() {
    // "Compete with me, and I too" -- no main verb, and not a defect.
    let tree = DiscourseParser::parse_verse("張り合うと私も", &japanese()).expect("readable");
    assert_eq!(count(&tree, NodeType::LINE), 1);
    assert_eq!(count(&tree, NodeType::CLAUSE), 1);
    assert_eq!(
        texts(&tree, "張り合うと私も", NodeType::CLAUSE),
        vec!["張り合うと私も"]
    );
    // Nothing is reported as an error, because nothing failed.
    assert_eq!(count(&tree, NodeType::ERROR), 0);
}

#[test]
fn a_line_with_two_boundaries_holds_two_clauses() {
    let source = "なぜもっと静かに。好きだよ。";
    let tree = DiscourseParser::parse_verse(source, &japanese()).expect("readable");
    assert_eq!(count(&tree, NodeType::LINE), 1);
    assert_eq!(
        texts(&tree, source, NodeType::CLAUSE),
        vec!["なぜもっと静かに。", "好きだよ。"]
    );
    assert!(tiles(&tree, source));
}

#[test]
fn prose_and_verse_read_the_same_text_differently() {
    // One line ending in a full stop, then another: prose runs them together
    // into sentences across the break, verse keeps the break.
    let source = "君と逢ってから\nらんまらんまで";
    let prose = DiscourseParser::parse(source, &japanese()).expect("prose");
    let verse = DiscourseParser::parse_verse(source, &japanese()).expect("verse");
    assert_eq!(count(&prose, NodeType::LINE), 0);
    assert_eq!(count(&prose, NodeType::PARAGRAPH), 1);
    assert_eq!(count(&verse, NodeType::LINE), 2);
    // Both readings are lossless; only their structure differs.
    assert!(tiles(&prose, source));
    assert!(tiles(&verse, source));
}

#[test]
fn trailing_and_leading_blank_lines_belong_to_the_stanza() {
    let source = "\n\n君と逢ってから\n\n";
    let tree = DiscourseParser::parse_verse(source, &japanese()).expect("readable");
    assert_eq!(count(&tree, NodeType::LINE), 1);
    assert_eq!(texts(&tree, source, NodeType::LINE), vec!["君と逢ってから"]);
    assert!(tiles(&tree, source));
}

#[test]
fn parse_form_agrees_with_the_named_readers() {
    let form = TextForm::from_name("Verse").expect("Verse is a form");
    assert_eq!(form, TextForm::Verse);
    assert_eq!(form.name(), "Verse");
    assert_eq!(TextForm::default(), TextForm::Prose);
    assert_eq!(TextForm::from_name("Haiku"), None);
    assert!("NotAForm".parse::<TextForm>().is_err());
    let by_form = DiscourseParser::parse_form(VERSE, &japanese(), TextForm::Verse).expect("verse");
    let by_name = DiscourseParser::parse_verse(VERSE, &japanese()).expect("verse");
    assert_eq!(
        texts(&by_form, VERSE, NodeType::LINE),
        texts(&by_name, VERSE, NodeType::LINE)
    );
    let prose = DiscourseParser::parse_form(VERSE, &japanese(), TextForm::Prose).expect("prose");
    assert_eq!(count(&prose, NodeType::LINE), 0);
}

#[test]
fn the_new_node_types_name_their_ids() {
    assert_eq!(NodeType::LINE.name(), Some("Line"));
    assert_eq!(NodeType::STANZA.name(), Some("Stanza"));
    assert_eq!(NodeType::from_name("Line"), Some(NodeType::LINE));
    assert_eq!(NodeType::from_name("Stanza"), Some(NodeType::STANZA));
    // They sit in the discourse range, after Emphasis, and stay distinct.
    assert_ne!(NodeType::LINE, NodeType::STANZA);
    assert_ne!(NodeType::LINE, NodeType::SENTENCE);
    assert!(NodeType::LINE.is_core());
}
