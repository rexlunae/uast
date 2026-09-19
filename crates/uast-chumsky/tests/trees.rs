use serde_json::json;
use uast_chumsky::ChumskyParser;
use uast_core::{AttributeValue, NodeId, NodeType, Span, Tree, TreeBuilder, Uast};

fn leaf(builder: &mut TreeBuilder, kind: NodeType) -> NodeId {
    builder.push_leaf(kind, Span::EMPTY, Vec::new()).unwrap()
}

fn tree(kind: NodeType) -> Tree {
    let mut builder = TreeBuilder::new();
    let children = match kind {
        NodeType::MEMBER => vec![
            leaf(&mut builder, NodeType::STRING),
            leaf(&mut builder, NodeType::NULL),
        ],
        NodeType::ARGUMENT | NodeType::DECORATOR => vec![leaf(&mut builder, NodeType::NAME)],
        NodeType::CLASS_DEF | NodeType::FUNCTION_DEF => vec![leaf(&mut builder, NodeType::BLOCK)],
        NodeType::IF => vec![
            leaf(&mut builder, NodeType::BOOLEAN),
            leaf(&mut builder, NodeType::BLOCK),
        ],
        _ => Vec::new(),
    };
    let body = builder
        .push(
            if kind == NodeType::ROOT {
                NodeType::GROUP
            } else {
                kind
            },
            Span::EMPTY,
            Vec::new(),
            &children,
        )
        .unwrap();
    let body = if kind == NodeType::BARRIER {
        builder
            .push(
                NodeType::STREAM,
                Span::EMPTY,
                vec![(
                    "effects".into(),
                    AttributeValue::Text("call,external,pure,read,write".into()),
                )],
                &[body],
            )
            .unwrap()
    } else {
        body
    };
    let root = builder
        .push(
            NodeType::ROOT,
            Span::new(0, 100).unwrap(),
            vec![
                ("min".into(), AttributeValue::Integer(i64::MIN)),
                ("max".into(), AttributeValue::Integer(i64::MAX)),
                ("enabled".into(), AttributeValue::Flag(true)),
                ("disabled".into(), AttributeValue::Flag(false)),
                ("body".into(), AttributeValue::NodeRef(body)),
                ("label".into(), AttributeValue::Text("tree".into())),
            ],
            &[body],
        )
        .unwrap();
    builder.finish(root).unwrap()
}

#[test]
fn parses_all_42_core_node_types_without_losing_attributes_or_spans() {
    let types: Vec<_> = (0..=u8::MAX)
        .map(NodeType::core)
        .filter(|kind| kind.name().is_some())
        .collect();
    assert_eq!(types.len(), 42);
    for kind in types {
        let expected = Uast::Tree(tree(kind));
        for source in [
            serde_json::to_string(&expected).unwrap(),
            serde_json::to_string_pretty(&expected).unwrap(),
        ] {
            assert_eq!(
                ChumskyParser::parse(&source).unwrap(),
                expected,
                "{:?}",
                kind.name()
            );
        }
    }
}

#[test]
fn preserves_opaque_dialect_nodes() {
    for dialect in [1, 2, 3, 255] {
        let expected = Uast::Tree(tree(NodeType::dialect(dialect, 255)));
        let source = serde_json::to_string(&expected).unwrap();
        assert_eq!(ChumskyParser::parse(&source).unwrap(), expected);
        assert_eq!(
            ChumskyParser::parse(&format!("[{source}, empty]")).unwrap(),
            Uast::Stream([expected, Uast::Empty].into_iter().collect())
        );
    }
}

#[test]
fn preserves_nested_ordered_trees() {
    let mut builder = TreeBuilder::new();
    let first = leaf(&mut builder, NodeType::STRING);
    let second = leaf(&mut builder, NodeType::NUMBER);
    let member = builder
        .push(NodeType::MEMBER, Span::EMPTY, Vec::new(), &[first, second])
        .unwrap();
    let object = builder
        .push(NodeType::OBJECT, Span::EMPTY, Vec::new(), &[member])
        .unwrap();
    let root = builder
        .push(
            NodeType::ROOT,
            Span::EMPTY,
            vec![("language".into(), AttributeValue::Text("json".into()))],
            &[object],
        )
        .unwrap();
    let expected = Uast::Tree(builder.finish(root).unwrap());
    let source = serde_json::to_string(&expected).unwrap();
    assert_eq!(ChumskyParser::parse(&source).unwrap(), expected);
}

#[test]
fn rejects_malformed_arenas_and_production_rules() {
    let valid = serde_json::to_value(Uast::Tree(tree(NodeType::TOKEN))).unwrap();
    for (pointer, replacement) in [
        ("/Tree/root", json!(99)),
        ("/Tree/nodes/1/children", json!([])),
        ("/Tree/nodes/1/children", json!([99])),
        ("/Tree/nodes/1/children", json!([1])),
        ("/Tree/nodes/0/children", json!([0])),
        ("/Tree/nodes/0/subtree_size", json!(2)),
        ("/Tree/nodes/0/node_type/type_id", json!(0xF1)),
        ("/Tree/nodes/0/node_type/type_id", json!(0x21)),
        ("/Tree/nodes/0/node_type/type_id", json!(0x31)),
        ("/Tree/nodes/0/span", json!({"start":200,"end":300})),
        ("/Tree/nodes/0/node_type/type_id", json!(256)),
        ("/Tree/nodes/0/node_type/dialect", json!(-1)),
        ("/Tree/nodes/0/span/start", json!(-1)),
    ] {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(pointer).unwrap() = replacement;
        let source = invalid.to_string();
        assert!(ChumskyParser::parse(&source).is_err(), "{source}");
    }
}

#[test]
fn parses_deep_flat_arenas_without_recursive_validation() {
    let mut builder = TreeBuilder::new();
    let mut body = leaf(&mut builder, NodeType::TOKEN);
    for _ in 0..10_000 {
        body = builder
            .push(NodeType::GROUP, Span::EMPTY, Vec::new(), &[body])
            .unwrap();
    }
    let root = builder
        .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[body])
        .unwrap();
    let expected = Uast::Tree(builder.finish(root).unwrap());
    let source = serde_json::to_string(&expected).unwrap();
    assert_eq!(ChumskyParser::parse(&source).unwrap(), expected);
}
