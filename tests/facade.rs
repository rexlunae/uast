//! A client reaches a dialect through the facade.
//!
//! These tests name types through `uast` alone, so a re-export that goes
//! missing is a compile error here rather than a second dependency downstream.

#[cfg(feature = "gguf")]
#[test]
fn the_gguf_dialect_is_available_beside_its_parser() {
    use uast::{GgufNode, GgufParser, NodeType};

    // The kinds resolve through the facade, and a name finds the kind again.
    let node_type: NodeType = GgufNode::Model.node_type();
    assert_eq!(
        node_type,
        GgufNode::from_name("Model")
            .expect("a known name")
            .node_type()
    );

    // The parser that emits them is reached through the same crate.
    let _: fn(&[u8]) -> Result<uast::GgufFile, uast::GgufError> = GgufParser::parse;
}
