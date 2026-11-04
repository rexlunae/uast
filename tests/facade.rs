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
    // A container is read from a stream, and a slice is one.
    assert_eq!(
        GgufParser::read(&b"NOPE"[..]),
        Err(uast::GgufError::NotGguf)
    );
}

#[cfg(feature = "json")]
#[test]
fn the_json_dialect_is_available_as_one_tree() {
    use uast::{JsonParser, NodeType, Uast};

    let Uast::Tree(tree) = JsonParser::parse(r#"{"a": [1, true]}"#).expect("a document") else {
        panic!("expected a spine tree");
    };

    let object = tree.body().expect("a body");
    assert_eq!(tree.node(object).node_type, NodeType::OBJECT);
}

#[cfg(feature = "safetensors")]
#[test]
fn the_safetensors_dialect_is_available_beside_its_parser() {
    use uast::{NodeType, SafetensorsDtype, SafetensorsNode, SafetensorsParser};

    let node_type: NodeType = SafetensorsNode::Tensor.node_type();
    assert_eq!(
        node_type,
        SafetensorsNode::from_name("Tensor")
            .expect("a known name")
            .node_type()
    );
    assert_eq!(SafetensorsDtype::from_name("BF16").name(), "BF16");

    // A container is read from a seekable stream, and a cursor is one.
    let empty = std::io::Cursor::new(&b""[..]);
    assert_eq!(
        SafetensorsParser::read(empty),
        Err(uast::SafetensorsError::Truncated)
    );
}
