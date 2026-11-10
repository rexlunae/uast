//! The compact view (rexlunae/uast#139) against the file that motivated it:
//! Chromium's `base/third_party/cityhash/city.cc`, whose lossless tree
//! serializes to about a hundred times its source.

use uast_core::{
    AttributeValue, CompactOptions, CompactTree, Emitted, LiteralKind, MappingError, Tree,
};
use uast_treesitter::{
    CFamilyLanguage, KindMapper, comment, group, literal, name, parse_with, token_attributes,
};

const CITY: &str = include_str!("fixtures/cityhash/city.cc");

/// A C++ mapper shaped like the Rust one: names, literals, comments, tokens,
/// and a group for everything else.
struct CppMapper;

impl KindMapper for CppMapper {
    fn map(&self, node: tree_sitter::Node<'_>, source: &str) -> Result<Emitted, MappingError> {
        let kind = node.kind();
        match kind {
            "identifier"
            | "field_identifier"
            | "type_identifier"
            | "namespace_identifier"
            | "primitive_type" => name(node.utf8_text(source.as_bytes()).unwrap_or("").into()),
            "number_literal" => literal(LiteralKind::Number),
            "comment" => comment(),
            _ if !node.is_named() && node.child_count() == 0 => token_attributes(kind),
            _ => group(kind),
        }
    }
}

fn city() -> Tree {
    parse_with(
        CFamilyLanguage::Cpp.grammar(),
        &CFamilyLanguage::Cpp.source_language(),
        &CppMapper,
        CITY,
    )
    .expect("city.cc parses")
}

#[test]
fn city_cc_compacts_to_about_twice_its_source() {
    let tree = city();
    let lossless = serde_json::to_string(&tree).expect("serializes").len();
    let compact = CompactTree::from_tree(&tree, Some(CITY), &CompactOptions::default());
    let size = serde_json::to_string(&compact).expect("serializes").len();
    eprintln!(
        "city.cc: source {} B, lossless {} B, compact {} B ({:.2}x)",
        CITY.len(),
        lossless,
        size,
        size as f64 / CITY.len() as f64
    );
    // The issue asks for "at most about 2x". Measured: 35,205 bytes, 2.11x,
    // down from 1,767,325 (106x). The bound leaves a little room for
    // grammar updates without letting the view regress.
    assert!(
        size * 100 <= CITY.len() * 215,
        "compact view is {size} bytes"
    );
}

#[test]
fn city_cc_compact_is_a_projection_of_the_lossless_tree() {
    let tree = city();
    for options in [
        CompactOptions::default(),
        CompactOptions::outline(),
        CompactOptions::everything(),
    ] {
        let compact = CompactTree::from_tree(&tree, Some(CITY), &options);
        compact
            .check_projection(&tree, Some(CITY))
            .expect("a projection");
        let json = serde_json::to_string(&compact).expect("serializes");
        let back: CompactTree = serde_json::from_str(&json).expect("deserializes");
        assert_eq!(back, compact);
    }
}

#[test]
fn every_named_node_its_kind_and_field_survive() {
    let tree = city();
    let compact = CompactTree::from_tree(&tree, Some(CITY), &CompactOptions::default());
    let mut kept = std::collections::HashMap::new();
    for node in compact.nodes() {
        kept.insert(
            (node.span, compact.syntax_kind(node).map(str::to_string)),
            compact.field(node).map(str::to_string),
        );
    }
    let mut named = 0;
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if node.attribute("syntax_named") != Some(&AttributeValue::Flag(true)) {
            continue;
        }
        named += 1;
        let kind = node
            .attribute("syntax_kind")
            .and_then(AttributeValue::as_text)
            .map(str::to_string);
        let field = node
            .attribute("syntax_field")
            .and_then(AttributeValue::as_text)
            .map(str::to_string);
        assert_eq!(
            kept.get(&(node.span, kind.clone())),
            Some(&field),
            "{kind:?} at {:?}",
            node.span
        );
    }
    assert!(named > 1000, "city.cc has {named} named nodes");
}

#[test]
fn the_outline_is_smaller_still() {
    let tree = city();
    let full = CompactTree::from_tree(&tree, Some(CITY), &CompactOptions::default());
    let outline = CompactTree::from_tree(&tree, Some(CITY), &CompactOptions::outline());
    assert!(
        outline.nodes().len() * 4 < full.nodes().len(),
        "{} of {}",
        outline.nodes().len(),
        full.nodes().len()
    );
    let functions = outline
        .nodes()
        .iter()
        .filter(|n| outline.syntax_kind(n) == Some("function_definition"))
        .count();
    assert!(functions > 20, "{functions} function definitions");
}
