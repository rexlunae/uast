// Property tests for the tree spine invariants of spec 0001.
//
// These generate randomized trees from scalar seeds and check, over many
// datapoints: construction is always well-formed (INV-1), a finished tree
// holds no holes (PR-2), subtree access visits exactly the recorded extent
// (spec layout), serde JSON round-trip is the identity including unknown
// dialects (G-1/G-2, INV-3), and filling a hole completes the tree while
// leaving the receiver untouched (INV-5/INV-6).

use crate::tree::{AttributeValue, NodeId, NodeType, Span, Tree, TreeBuilder};
use proptest::prelude::*;

/// A deterministic, well-formed `depth`-node chain under a `Root`.
/// Every third value becomes an unknown-dialect opaque node, so dialect
/// opacity is exercised naturally.
fn build_forest(depth: u32, seed: u32) -> Tree {
    let mut builder = TreeBuilder::new();
    let mut prev: Option<NodeId> = None;
    let mut state = seed + 0x9E37_79B9u32;
    let mut n = 0u32;
    while n < depth {
        n += 1;
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let v: u16 = (state & 0xFFFF) as u16;
        // Dialects 1..7 are registry-unassigned (opaque to consumers);
        // dialect 0 is core and must never be minted here, or we would
        // accidentally build real core nodes like Barrier.
        let node_type = if v % 3 == 0 {
            NodeType::dialect(1 + (v % 7) as u8, ((v as u32) >> 8) as u8)
        } else {
            NodeType::TOKEN
        };
        let attrs = vec![("seed".to_string(), AttributeValue::Integer(v as i64))];
        prev = Some(match prev {
            Some(child) => builder
                .push(node_type, Span::EMPTY, attrs, &[child])
                .expect("interior node"),
            None => builder
                .push_leaf(node_type, Span::EMPTY, attrs)
                .expect("leaf"),
        });
    }
    let root: NodeId;
    if let Some(body) = prev {
        root = builder
            .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[body])
            .expect("root");
    } else {
        let body = builder
            .push_leaf(NodeType::GROUP, Span::EMPTY, Vec::new())
            .expect("empty body");
        root = builder
            .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[body])
            .expect("root");
    }
    builder.finish(root).expect("well-formed")
}

/// A `Root`-wrapped `Token` with a seed attribute, for filling holes.
fn wrapped_token(seed: u32) -> Tree {
    let mut builder = TreeBuilder::new();
    let token = builder
        .push_leaf(
            NodeType::TOKEN,
            Span::EMPTY,
            vec![("seed".to_string(), AttributeValue::Integer(seed as i64))],
        )
        .expect("token");
    let root = builder
        .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[token])
        .expect("root");
    builder.finish(root).expect("wrapped token")
}

/// Builds `root -> sentence -> [word, hole(expect Token), period]`.
fn sentence_with_hole() -> (Tree, NodeId) {
    let mut builder = TreeBuilder::new();
    let word = builder
        .push_leaf(
            NodeType::TOKEN,
            Span::new(0, 5).expect("word span"),
            vec![("kind".to_string(), AttributeValue::Text("word".to_string()))],
        )
        .expect("word");
    let hole = builder
        .push_leaf(
            NodeType::HOLE,
            Span::EMPTY,
            vec![(
                "expect".to_string(),
                AttributeValue::Text("Token".to_string()),
            )],
        )
        .expect("hole");
    let period = builder
        .push_leaf(
            NodeType::TOKEN,
            Span::new(5, 6).expect("period span"),
            vec![(
                "kind".to_string(),
                AttributeValue::Text("symbol".to_string()),
            )],
        )
        .expect("period");
    let sentence = builder
        .push(
            NodeType::SENTENCE,
            Span::new(0, 6).expect("sentence span"),
            Vec::new(),
            &[word, hole, period],
        )
        .expect("sentence");
    let root = builder
        .push(
            NodeType::ROOT,
            Span::new(0, 6).expect("root span"),
            Vec::new(),
            &[sentence],
        )
        .expect("root");
    (builder.finish(root).expect("well-formed"), hole)
}

proptest! {
    #[test]
    fn constructed_trees_are_well_formed_and_round_trip(depth in 0u32..64, seed in 0u32..16536) {
        let tree = build_forest(depth, seed);
        // INV-1 / PR-1..PR-4
        let _ = tree.check().expect("constructed tree is well formed");
        // PR-2: no holes in a finished tree
        prop_assert!(tree.is_finished());
        // G-1 / INV-3: serde round trip is the identity
        let json = serde_json::to_string(&tree).expect("serialize tree");
        let decoded = serde_json::from_str::<Tree>(&json).expect("deserialize tree");
        prop_assert_eq!(decoded.clone(), tree.clone());
        let _ = decoded.check().expect("round-tripped tree is well formed");
        // pre-order covers exactly the arena
        prop_assert_eq!(tree.pre_order_ids().len() as u32, tree.node(tree.root()).subtree_size);
        let expected: u32 = depth + 1 + (if depth == 0 { 1 } else { 0 });
        prop_assert_eq!(tree.pre_order_ids().len() as u32, expected);
    }

    #[test]
    fn every_subtree_visits_exactly_its_extent(id in 0u32..128, depth in 0u32..64, seed in 0u32..16536) {
        let tree = build_forest(depth, seed);
        let count = tree.pre_order_ids().len();
        if (id as usize) < count {
            let node_id = NodeId::new(id);
            let ids = tree.subtree_ids(node_id);
            prop_assert_eq!(ids.len() as u32, tree.node(node_id).subtree_size);
            prop_assert_eq!(ids[0], node_id);
            for j in 0..ids.len() {
                let _ = tree.try_node(ids[j]).expect("subtree id in bounds");
            }
        }
    }

    #[test]
    fn filling_the_hole_completes_and_preserves_the_receiver(seed in 0u32..16536) {
        let (tree, hole) = sentence_with_hole();
        let replacement = wrapped_token(seed);
        let refilled = tree
            .fill_hole(hole, &replacement)
            .expect("fill a Token into a Token slot");
        let _ = refilled.check().expect("filled tree is well formed");
        prop_assert!(refilled.is_finished());
        // one node swapped: the hole is gone, the token body is in
        prop_assert_eq!(refilled.pre_order_ids().len() as u32, tree.pre_order_ids().len() as u32);
        // INV-6: the receiver is untouched
        prop_assert!(!tree.is_finished());
        prop_assert!(tree.holes().contains(&hole));
    }
}
