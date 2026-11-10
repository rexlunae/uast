// The compact view against a hand-built tree for `f(x) // c`, shaped the way
// the tree-sitter bridge shapes one: grammar facts in `syntax_*` attributes,
// whitespace and punctuation as tokens.

use crate::tree::{
    AttributeValue, CompactError, CompactOptions, CompactTree, NodeId, NodeType, Span, Tree,
    TreeBuilder,
};

const SOURCE: &str = "f(x) // c";

fn text(value: &str) -> AttributeValue {
    AttributeValue::Text(value.to_string())
}

fn span(start: u64, end: u64) -> Span {
    Span::new(start, end).expect("ordered")
}

fn named(kind: &str, field: Option<&str>) -> Vec<(String, AttributeValue)> {
    let mut attrs = vec![
        ("syntax_kind".to_string(), text(kind)),
        ("syntax_named".to_string(), AttributeValue::Flag(true)),
    ];
    if let Some(field) = field {
        attrs.push(("syntax_field".to_string(), text(field)));
    }
    attrs
}

fn punct(b: &mut TreeBuilder, at: u64, symbol: &str) -> NodeId {
    b.push_leaf(
        NodeType::TOKEN,
        span(at, at + 1),
        vec![
            ("kind".to_string(), text("symbol")),
            ("role".to_string(), text(symbol)),
            ("syntax_kind".to_string(), text(symbol)),
            ("syntax_named".to_string(), AttributeValue::Flag(false)),
        ],
    )
    .expect("token")
}

fn tree() -> Tree {
    let mut b = TreeBuilder::new();
    let ident = |b: &mut TreeBuilder, start: u64, name: &str, field: &str| {
        let mut attrs = named("identifier", Some(field));
        attrs.push(("identifier".to_string(), text(name)));
        b.push_leaf(NodeType::NAME, span(start, start + 1), attrs)
            .expect("name")
    };
    let f = ident(&mut b, 0, "f", "function");
    let open = punct(&mut b, 1, "(");
    let x = ident(&mut b, 2, "x", "argument");
    let close = punct(&mut b, 3, ")");
    let mut call_attrs = named("call_expression", None);
    call_attrs.push(("role".to_string(), text("call_expression")));
    let call = b
        .push(
            NodeType::GROUP,
            span(0, 4),
            call_attrs,
            &[f, open, x, close],
        )
        .expect("call");
    let space = b
        .push_leaf(
            NodeType::TOKEN,
            span(4, 5),
            vec![("kind".to_string(), text("whitespace"))],
        )
        .expect("space");
    let comment = b
        .push_leaf(
            NodeType::TOKEN,
            span(5, 9),
            vec![
                ("kind".to_string(), text("comment")),
                ("syntax_kind".to_string(), text("comment")),
                ("syntax_named".to_string(), AttributeValue::Flag(true)),
            ],
        )
        .expect("comment");
    let mut unit_attrs = named("translation_unit", None);
    unit_attrs.push(("role".to_string(), text("translation_unit")));
    let unit = b
        .push(
            NodeType::GROUP,
            span(0, 9),
            unit_attrs,
            &[call, space, comment],
        )
        .expect("unit");
    let root = b
        .push(
            NodeType::ROOT,
            span(0, 9),
            vec![("language".to_string(), text("code:c++"))],
            &[unit],
        )
        .expect("root");
    b.finish(root).expect("well formed")
}

#[test]
fn the_default_view_keeps_named_nodes_and_comments_only() {
    let tree = tree();
    let compact = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::default());
    let kinds: Vec<_> = compact
        .nodes()
        .iter()
        .map(|n| compact.syntax_kind(n).unwrap_or("-"))
        .collect();
    assert_eq!(
        kinds,
        [
            "-",
            "translation_unit",
            "call_expression",
            "identifier",
            "identifier",
            "comment"
        ]
    );
    compact
        .check_projection(&tree, Some(SOURCE))
        .expect("a projection");
}

#[test]
fn identifiers_share_a_kind_and_recover_their_text_from_the_source() {
    let tree = tree();
    let compact = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::default());
    let names: Vec<_> = compact
        .nodes()
        .iter()
        .filter(|n| compact.node_type(n) == Some(NodeType::NAME))
        .collect();
    assert_eq!(names.len(), 2);
    assert_eq!(names[0].kind, names[1].kind, "one table entry for both");
    assert_eq!(compact.field(names[0]), Some("function"));
    assert_eq!(
        compact.attribute(names[1], "identifier", Some(SOURCE)),
        Some(text("x"))
    );
    assert_eq!(
        compact.attribute(names[1], "syntax_field", None),
        Some(text("argument"))
    );
    assert_eq!(compact.attribute(names[1], "identifier", None), None);
}

#[test]
fn children_count_direct_children_after_removal() {
    let tree = tree();
    let compact = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::default());
    // root -> unit -> {call, comment}; call -> {f, x}
    assert_eq!(compact.children_of(1), vec![2, 5]);
    assert_eq!(compact.children_of(2), vec![3, 4]);
}

#[test]
fn everything_keeps_every_node() {
    let tree = tree();
    let compact = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::everything());
    assert_eq!(compact.nodes().len(), tree.pre_order_ids().len());
    compact
        .check_projection(&tree, Some(SOURCE))
        .expect("a projection");
}

#[test]
fn without_source_every_attribute_is_stored() {
    let tree = tree();
    let compact = CompactTree::from_tree(&tree, None, &CompactOptions::default());
    assert!(compact.kinds().iter().all(|k| k.source_text.is_empty()));
    compact.check_projection(&tree, None).expect("a projection");
    // The view needs the source when it was built from it.
    let with = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::default());
    assert_eq!(
        with.check_projection(&tree, None),
        Err(CompactError::MissingSource { node: 3 })
    );
}

#[test]
fn collapsing_a_kind_keeps_the_node_and_drops_its_subtree() {
    let tree = tree();
    let options = CompactOptions {
        collapse_kinds: vec!["call_expression".to_string()],
        ..CompactOptions::default()
    };
    let compact = CompactTree::from_tree(&tree, Some(SOURCE), &options);
    assert_eq!(compact.nodes().len(), 4, "root, unit, call, comment");
    assert_eq!(compact.nodes()[2].children, 0);
    assert_eq!(compact.nodes()[2].span, span(0, 4));
    compact
        .check_projection(&tree, Some(SOURCE))
        .expect("a projection");
    let outline = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::outline());
    outline
        .check_projection(&tree, Some(SOURCE))
        .expect("a projection");
}

#[test]
fn a_view_of_another_tree_is_not_a_projection() {
    let tree = tree();
    let compact = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::default());
    let other = "g(y) // c";
    assert_eq!(
        compact.check_projection(&tree, Some(other)),
        Err(CompactError::Unmatched { node: 3 })
    );
}

#[test]
fn json_round_trips_and_rejects_an_unknown_version() {
    let tree = tree();
    let compact = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::default());
    let json = serde_json::to_string(&compact).expect("serializes");
    let back: CompactTree = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, compact);
    let future = json.replacen("\"v\":1", "\"v\":2", 1);
    let error = serde_json::from_str::<CompactTree>(&future).expect_err("refused");
    assert!(error.to_string().contains("version 2"), "{error}");
}

#[test]
fn the_json_is_short_arrays_with_relative_positions() {
    let tree = tree();
    let compact = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::default());
    let json: serde_json::Value = serde_json::to_value(&compact).expect("serializes");
    // root [0..9] -> unit [0..9] -> call [0..4] -> f [0..1], x [2..3]; comment [5..9]
    let root = &json["root"];
    let unit = &root[2][0];
    assert_eq!(unit[1], 0, "the unit ends where its comment does");
    let call = &unit[2][0];
    assert_eq!(
        call.as_array().expect("array").len(),
        3,
        "no gap at its parent's start"
    );
    assert_eq!(call[1], 1, "the call ends one byte after x, at `)`");
    let f = &call[2][0];
    assert_eq!(f[1], 1, "a leaf writes its length");
    let x = &call[2][1];
    assert_eq!(x.as_array().expect("array").len(), 3);
    assert_eq!(x[1], 1, "x starts one byte after f ends");
    let comment = &unit[2][1];
    assert_eq!(comment[1], 1, "the comment starts one byte after the call");
    assert_eq!(comment[2], 4);
}

#[test]
fn malformed_json_is_refused_not_misread() {
    let tree = tree();
    let compact = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::default());
    let good: serde_json::Value = serde_json::to_value(&compact).expect("serializes");
    let mut bad_shape = good.clone();
    bad_shape["root"][0] = 99.into();
    let mut negative = good.clone();
    negative["root"][2][0][2][0][2][0] = serde_json::json!([0, -5, 1]);
    let mut late_int = good.clone();
    late_int["root"] = serde_json::json!([0, 9, [], 3]);
    let mut wide = good.clone();
    wide["kinds"][0] = serde_json::json!(["Root", 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    for value in [bad_shape, negative, late_int, wide] {
        assert!(serde_json::from_value::<CompactTree>(value).is_err());
    }
}

#[test]
fn a_synthesized_node_after_real_ones_round_trips() {
    let mut b = TreeBuilder::new();
    let real = b
        .push_leaf(
            NodeType::NAME,
            span(3, 5),
            vec![("identifier".into(), text("ab"))],
        )
        .expect("name");
    let hole = b
        .push_leaf(NodeType::HOLE, Span::EMPTY, Vec::new())
        .expect("hole");
    let body = b
        .push(NodeType::GROUP, span(3, 5), Vec::new(), &[real, hole])
        .expect("group");
    let root = b
        .push(
            NodeType::ROOT,
            span(0, 5),
            vec![("language".into(), text("code:rust"))],
            &[body],
        )
        .expect("root");
    let tree = b.finish(root).expect("well formed");
    let compact = CompactTree::from_tree(&tree, Some("   ab"), &CompactOptions::default());
    let json = serde_json::to_string(&compact).expect("serializes");
    let back: CompactTree = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, compact, "{json}");
    back.check_projection(&tree, Some("   ab"))
        .expect("a projection");
}

#[test]
fn a_deep_tree_projects_and_writes_without_recursion_limits() {
    // 400 nested groups: deeper than serde_json reads back by default, which
    // must then be an error rather than a crash.
    let depth = 400u64;
    let mut b = TreeBuilder::new();
    let mut inner = b
        .push_leaf(
            NodeType::NAME,
            span(depth, depth + 1),
            vec![("identifier".into(), text("x"))],
        )
        .expect("leaf");
    for level in (0..depth).rev() {
        inner = b
            .push(
                NodeType::GROUP,
                span(level, 2 * depth + 1 - level),
                vec![("syntax_kind".into(), text("parenthesized"))],
                &[inner],
            )
            .expect("group");
    }
    let root = b
        .push(
            NodeType::ROOT,
            span(0, 2 * depth + 1),
            vec![("language".into(), text("code:c"))],
            &[inner],
        )
        .expect("root");
    let tree = b.finish(root).expect("well formed");
    let compact = CompactTree::from_tree(&tree, None, &CompactOptions::default());
    assert_eq!(compact.nodes().len() as u64, depth + 2);
    compact.check_projection(&tree, None).expect("a projection");
    let json = serde_json::to_string(&compact).expect("serializes");
    assert!(serde_json::from_str::<CompactTree>(&json).is_err());
}

#[test]
fn a_kept_punctuation_token_keeps_its_grammar_kind() {
    let tree = tree();
    let compact = CompactTree::from_tree(&tree, Some(SOURCE), &CompactOptions::everything());
    let open = compact
        .nodes()
        .iter()
        .find(|n| n.span == span(1, 2))
        .expect("the `(` token is kept");
    assert_eq!(compact.syntax_kind(open), Some("("));
    // Its role repeats the source and is recovered from it.
    assert_eq!(
        compact.attribute(open, "role", Some(SOURCE)),
        Some(text("("))
    );
}

#[test]
fn a_non_text_field_attribute_stays_in_the_kind() {
    let mut b = TreeBuilder::new();
    let leaf = b
        .push_leaf(
            NodeType::NAME,
            span(0, 1),
            vec![("syntax_field".into(), AttributeValue::Flag(true))],
        )
        .expect("leaf");
    let root = b
        .push(
            NodeType::ROOT,
            span(0, 1),
            vec![("language".into(), text("code:c"))],
            &[leaf],
        )
        .expect("root");
    let tree = b.finish(root).expect("well formed");
    let compact = CompactTree::from_tree(&tree, None, &CompactOptions::default());
    let leaf = &compact.nodes()[1];
    assert_eq!(compact.field(leaf), None);
    assert_eq!(
        compact.attribute(leaf, "syntax_field", None),
        Some(AttributeValue::Flag(true))
    );
    compact.check_projection(&tree, None).expect("a projection");
}

/// `a b c` where `b` refers to `a`, and `c` refers to a whitespace token
/// that the default view leaves out.
fn referencing_tree() -> Tree {
    let mut b = TreeBuilder::new();
    let a = b
        .push_leaf(
            NodeType::NAME,
            span(0, 1),
            vec![("identifier".into(), text("a"))],
        )
        .expect("a");
    let space = b
        .push_leaf(
            NodeType::TOKEN,
            span(1, 2),
            vec![("kind".into(), text("whitespace"))],
        )
        .expect("space");
    let r = b
        .push_leaf(
            NodeType::NAME,
            span(2, 3),
            vec![
                ("identifier".into(), text("b")),
                ("refers_to".into(), AttributeValue::NodeRef(a)),
            ],
        )
        .expect("b");
    let c = b
        .push_leaf(
            NodeType::NAME,
            span(4, 5),
            vec![
                ("identifier".into(), text("c")),
                ("refers_to".into(), AttributeValue::NodeRef(space)),
            ],
        )
        .expect("c");
    let group = b
        .push(NodeType::GROUP, span(0, 5), Vec::new(), &[a, space, r, c])
        .expect("group");
    let root = b
        .push(
            NodeType::ROOT,
            span(0, 5),
            vec![("language".into(), text("code:c"))],
            &[group],
        )
        .expect("root");
    b.finish(root).expect("well formed")
}

#[test]
fn references_name_compact_positions() {
    let tree = referencing_tree();
    let compact = CompactTree::from_tree(&tree, Some("a b c"), &CompactOptions::default());
    // root 0, group 1, a 2, b 3, c 4
    let target = |at: usize| compact.attribute(&compact.nodes()[at], "refers_to", None);
    assert_eq!(target(3), Some(AttributeValue::NodeRef(NodeId::new(2))));
    assert_eq!(
        target(4),
        Some(AttributeValue::NodeRef(NodeId::new(1))),
        "a removed target is stood in for by the kept node containing it"
    );
    compact
        .check_projection(&tree, Some("a b c"))
        .expect("a projection");
    let json = serde_json::to_string(&compact).expect("serializes");
    let back: CompactTree = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, compact);
}

#[test]
fn a_reference_past_the_last_node_is_refused() {
    let tree = referencing_tree();
    let compact = CompactTree::from_tree(&tree, Some("a b c"), &CompactOptions::default());
    let json = serde_json::to_string(&compact)
        .expect("serializes")
        .replace(r#"{"node":2}"#, r#"{"node":99}"#);
    assert!(serde_json::from_str::<CompactTree>(&json).is_err());
}

#[test]
fn a_reference_to_a_further_ancestor_is_not_a_projection() {
    let tree = referencing_tree();
    let compact = CompactTree::from_tree(&tree, Some("a b c"), &CompactOptions::default());
    let json = serde_json::to_string(&compact)
        .expect("serializes")
        .replace(r#"{"node":2}"#, r#"{"node":0}"#);
    let wrong: CompactTree = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(
        wrong.check_projection(&tree, Some("a b c")),
        Err(CompactError::Unmatched { node: 3 })
    );
}

#[test]
fn a_wrong_reference_is_not_a_projection() {
    let tree = referencing_tree();
    let compact = CompactTree::from_tree(&tree, Some("a b c"), &CompactOptions::default());
    let json = serde_json::to_string(&compact)
        .expect("serializes")
        .replace(r#"{"node":2}"#, r#"{"node":4}"#);
    let wrong: CompactTree = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(
        wrong.check_projection(&tree, Some("a b c")),
        Err(CompactError::Unmatched { node: 3 })
    );
}
