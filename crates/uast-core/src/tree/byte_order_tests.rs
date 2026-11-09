// The effective byte order (spec 0001 §4.4): a `byte_order` on any node governs its
// subtree, a nearer one overrides it, and a tree that states none has none.

use crate::tree::{AttributeValue, NodeType, Span, TreeBuilder, TreeError};
use crate::{ByteOrder, MachineNode, NodeId};

fn order(name: &str) -> Vec<(String, AttributeValue)> {
    vec![("byte_order".into(), AttributeValue::Text(name.into()))]
}

#[test]
fn an_order_is_inherited_and_a_nearer_one_overrides_it() {
    // A big-endian MIPS program whose second section was assembled little-endian.
    let mut builder = TreeBuilder::new();
    let first = builder
        .push_leaf(
            MachineNode::Instruction.node_type(),
            Span { start: 0, end: 4 },
            Vec::new(),
        )
        .unwrap();
    let big = builder
        .push(
            MachineNode::Section.node_type(),
            Span { start: 0, end: 4 },
            Vec::new(),
            &[first],
        )
        .unwrap();
    let second = builder
        .push_leaf(
            MachineNode::Instruction.node_type(),
            Span { start: 4, end: 8 },
            Vec::new(),
        )
        .unwrap();
    let little = builder
        .push(
            MachineNode::Section.node_type(),
            Span { start: 4, end: 8 },
            order("little"),
            &[second],
        )
        .unwrap();
    let program = builder
        .push(
            MachineNode::Program.node_type(),
            Span { start: 0, end: 8 },
            order("big"),
            &[big, little],
        )
        .unwrap();
    let root = builder
        .push(
            NodeType::ROOT,
            Span { start: 0, end: 8 },
            Vec::new(),
            &[program],
        )
        .unwrap();
    let tree = builder.finish(root).unwrap();

    assert_eq!(tree.byte_order_of(first).unwrap(), Some(ByteOrder::Big));
    assert_eq!(tree.byte_order_of(big).unwrap(), Some(ByteOrder::Big));
    assert_eq!(tree.byte_order_of(second).unwrap(), Some(ByteOrder::Little));
    assert_eq!(
        tree.byte_order_of(root).unwrap(),
        None,
        "the root states none"
    );
    assert_eq!(
        tree.byte_order_of(NodeId::new(999)),
        Err(TreeError::UnknownNode {
            id: NodeId::new(999)
        })
    );
}

#[test]
fn an_order_that_is_not_little_or_big_is_an_error() {
    let mut builder = TreeBuilder::new();
    let program = builder
        .push_leaf(
            MachineNode::Program.node_type(),
            Span::EMPTY,
            order("middle"),
        )
        .unwrap();
    let root = builder
        .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[program])
        .unwrap();
    let tree = builder.finish(root).unwrap();
    assert_eq!(
        tree.byte_order_of(program),
        Err(TreeError::InvalidByteOrder { id: program })
    );
}
