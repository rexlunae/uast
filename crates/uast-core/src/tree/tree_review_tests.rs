// Targeted regression tests for the Devin review findings on the tree
// spine (PR comments 0001-0004): malformed-arena totality, production
// validation, disjoint reachability, and orphan rejection.
//
// These construct arenas directly through `Tree::from_parts` — the same
// path serde uses when deserializing — exercising `check` as a defense
// against malformed input, not only against builder-produced trees.

use crate::tree::{AttributeValue, Node, NodeId, NodeType, Span, Tree, TreeError};

fn leaf(node_type: NodeType) -> Node {
    Node {
        node_type,
        span: Span::EMPTY,
        attributes: Vec::new(),
        children: Vec::new(),
        subtree_size: 1,
    }
}

fn interior(node_type: NodeType, children: Vec<NodeId>, subtree_size: u32) -> Node {
    Node {
        node_type,
        span: Span::EMPTY,
        attributes: Vec::new(),
        children,
        subtree_size,
    }
}

fn root_with(body: NodeId, subtree_size: u32, language: Option<&str>) -> Node {
    let attributes: Vec<(String, AttributeValue)> = if let Some(lang) = language {
        vec![(
            "language".to_string(),
            AttributeValue::Text(lang.to_string()),
        )]
    } else {
        Vec::new()
    };
    Node {
        node_type: NodeType::ROOT,
        span: Span::EMPTY,
        attributes,
        children: vec![body],
        subtree_size,
    }
}

fn root_plain(children: Vec<NodeId>, subtree_size: u32) -> Node {
    Node {
        node_type: NodeType::ROOT,
        span: Span::EMPTY,
        attributes: Vec::new(),
        children,
        subtree_size,
    }
}

#[test]
fn check_is_total_over_a_deserialized_empty_arena() {
    // BUG_0001: serde can build an empty arena with a root id.
    let empty = Tree::from_parts(Vec::new(), NodeId::new(0));
    let err = empty.check().expect_err("root out of range");
    assert!(matches!(err, TreeError::UnknownNode { id } if id == NodeId::new(0)));
}

#[test]
fn check_reports_out_of_range_children_without_panicking() {
    // BUG_0001: a malformed arena whose child id is out of range.
    let bad = Tree::from_parts(
        vec![Node {
            node_type: NodeType::ROOT,
            span: Span::EMPTY,
            attributes: Vec::new(),
            children: vec![NodeId::new(99)],
            subtree_size: 2,
        }],
        NodeId::new(0),
    );
    let err = bad.check().expect_err("child out of range");
    assert!(matches!(err, TreeError::UnknownNode { id } if id == NodeId::new(99)));
}

#[test]
fn check_rejects_a_leaf_type_with_children() {
    // BUG_0002: a Token (a leaf) carrying a child violates §5.2.
    // Arena: [TOKEN(0) child 2, ROOT(1) child 0, GROUP(2) leaf]
    let bad = Tree::from_parts(
        vec![
            Node {
                node_type: NodeType::TOKEN,
                span: Span::EMPTY,
                attributes: Vec::new(),
                children: vec![NodeId::new(2)],
                subtree_size: 2,
            },
            root_plain(vec![NodeId::new(0)], 3),
            leaf(NodeType::GROUP),
        ],
        NodeId::new(1),
    );
    let err = bad.check().expect_err("Token is a leaf");
    assert!(matches!(err, TreeError::UnexpectedArity { .. }));
}

#[test]
fn check_enforces_member_key_and_if_arity() {
    // BUG_0002: Member's first child must be a String key.
    let bad = Tree::from_parts(
        vec![
            leaf(NodeType::NUMBER),
            leaf(NodeType::STRING),
            interior(NodeType::MEMBER, vec![NodeId::new(0), NodeId::new(1)], 3),
            root_plain(vec![NodeId::new(2)], 4),
        ],
        NodeId::new(3),
    );
    let err = bad.check().expect_err("Member key is not a String");
    assert!(matches!(err, TreeError::MemberKeyNotString { .. }));

    // BUG_0002: If with a single child violates the arity rule.
    let bad_if = Tree::from_parts(
        vec![
            leaf(NodeType::BLOCK),
            interior(NodeType::IF, vec![NodeId::new(0)], 2),
            root_plain(vec![NodeId::new(1)], 3),
        ],
        NodeId::new(2),
    );
    let err_if = bad_if.check().expect_err("If needs two or three children");
    assert!(matches!(err_if, TreeError::UnexpectedArity { .. }));
}

#[test]
fn check_validates_root_language_against_body_type() {
    // BUG_0002: Root language=json with a non-JSON body is rejected.
    let bad = Tree::from_parts(
        vec![
            leaf(NodeType::DISCOURSE),
            root_with(NodeId::new(0), 2, Some("json")),
        ],
        NodeId::new(1),
    );
    let err = bad.check().expect_err("json root needs an Object or Array");
    assert!(matches!(err, TreeError::BadRootBody { .. }));

    // A well-formed JSON document passes.
    let valid = Tree::from_parts(
        vec![
            leaf(NodeType::STRING),
            leaf(NodeType::NUMBER),
            interior(NodeType::MEMBER, vec![NodeId::new(0), NodeId::new(1)], 3),
            interior(NodeType::OBJECT, vec![NodeId::new(2)], 4),
            root_with(NodeId::new(3), 5, Some("json")),
        ],
        NodeId::new(4),
    );
    let _ = valid.check().expect("valid JSON document");
}

#[test]
fn check_rejects_an_orphan_slot() {
    // BUG_0004: an arena entry not reachable from the root is an error.
    // Arena: [GROUP(0) leaf, ROOT(1) child 0, GROUP(2) orphan leaf]
    let bad = Tree::from_parts(
        vec![
            leaf(NodeType::GROUP),
            root_plain(vec![NodeId::new(0)], 2),
            leaf(NodeType::GROUP),
        ],
        NodeId::new(1),
    );
    let err = bad.check().expect_err("node 2 is an orphan");
    assert!(matches!(err, TreeError::Unreachable { id } if id == NodeId::new(2)));
}

#[test]
fn check_rejects_a_self_cycle() {
    // BUG_0003: a self cycle is reported, not a stack overflow.
    let cyc = Tree::from_parts(
        vec![Node {
            node_type: NodeType::ROOT,
            span: Span::EMPTY,
            attributes: Vec::new(),
            children: vec![NodeId::new(0)],
            subtree_size: 1,
        }],
        NodeId::new(0),
    );
    let err = cyc.check().expect_err("cycle rejected");
    // A cycle never has a consistent subtree size, so validation can reject
    // it at the size check or at repeated-node detection; either way it must
    // return an error and never panic or overflow the stack.
    match err {
        TreeError::SizeMismatch { .. } | TreeError::SharedChild { .. } => {}
        other => panic!("unexpected cycle error: {other:?}"),
    }
}

#[test]
fn builder_rejects_a_child_twice_and_a_child_with_two_parents() {
    // BUG_0003 at the builder: a child twice in one list, or a child
    // that already has a parent, are both rejected.
    let mut b = crate::tree::TreeBuilder::new();
    let tok = b
        .push_leaf(NodeType::TOKEN, Span::EMPTY, Vec::new())
        .expect("tok");
    let err = b
        .push(NodeType::GROUP, Span::EMPTY, Vec::new(), &[tok, tok])
        .expect_err("token listed twice");
    assert!(matches!(err, TreeError::MultipleParents { .. }));

    let g1 = b
        .push(NodeType::GROUP, Span::EMPTY, Vec::new(), &[tok])
        .expect("g1 claims tok");
    let err2 = b
        .push(NodeType::GROUP, Span::EMPTY, Vec::new(), &[tok])
        .expect_err("tok already has a parent");
    assert!(matches!(err2, TreeError::MultipleParents { .. }));
    let _ = g1;
}

#[test]
fn builder_finish_rejects_unreachable_nodes() {
    // BUG_0004 at the builder: an unused node fails finalization.
    let mut b = crate::tree::TreeBuilder::new();
    let _ = b
        .push_leaf(NodeType::TOKEN, Span::EMPTY, Vec::new())
        .expect("unused token");
    let body = b
        .push_leaf(NodeType::GROUP, Span::EMPTY, Vec::new())
        .expect("body");
    let root = b
        .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[body])
        .expect("root");
    let err = b
        .finish(root)
        .expect_err("node 0 is not reachable from the root");
    assert!(matches!(err, TreeError::Unreachable { id } if id == NodeId::new(0)));
}
